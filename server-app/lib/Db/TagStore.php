<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Db;

use OCA\PersonalTags\Service\TagNormalizer;
use OCP\DB\Exception as DbException;
use OCP\DB\QueryBuilder\IQueryBuilder;
use OCP\IDBConnection;

/**
 * Database access for tag assignments, the per-file change log and the per-user revision counters.
 *
 * Tags passed in must already be normalized by TagNormalizer.
 */
class TagStore {
	public const ASSIGNMENTS = 'personal_tags_assignments';
	public const CHANGES = 'personal_tags_changes';
	public const COUNTERS = 'personal_tags_counters';

	private const CHUNK_SIZE = 1000;
	private const MAX_ATTEMPTS = 3;

	public function __construct(
		private IDBConnection $db,
		private TagNormalizer $normalizer,
	) {
	}

	/**
	 * @return list<string> sorted by byte value
	 */
	public function getTags(string $userId, int $fileId): array {
		return $this->getTagsForFiles($userId, [$fileId])[$fileId] ?? [];
	}

	/**
	 * @param list<int> $fileIds
	 * @return array<int, list<string>> tags per file ID; files without tags are missing
	 */
	public function getTagsForFiles(string $userId, array $fileIds): array {
		$result = [];
		foreach (array_chunk(array_values(array_unique($fileIds)), self::CHUNK_SIZE) as $chunk) {
			$qb = $this->db->getQueryBuilder();
			$qb->select('file_id', 'tag')
				->from(self::ASSIGNMENTS)
				->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
				->andWhere($qb->expr()->in('file_id', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_INT_ARRAY)));
			$cursor = $qb->executeQuery();
			while ($row = $cursor->fetchAssociative()) {
				$result[(int)$row['file_id']][] = (string)$row['tag'];
			}
			$cursor->closeCursor();
		}
		foreach ($result as &$tags) {
			sort($tags, SORT_STRING);
		}
		return $result;
	}

	/**
	 * Adds and removes tags of a file atomically and records the change.
	 *
	 * @param list<string> $add
	 * @param list<string> $remove
	 * @return array{tags: list<string>, revision: int, changed: bool} the resulting tags and the file's revision
	 */
	public function applyChange(string $userId, int $fileId, array $add, array $remove, int $now): array {
		for ($attempt = 1; ; $attempt++) {
			$this->db->beginTransaction();
			try {
				$result = $this->applyChangeInTransaction($userId, $fileId, $add, $remove, $now);
				$this->db->commit();
				return $result;
			} catch (DbException $e) {
				$this->db->rollBack();
				// A concurrent request inserted the same row first; the retry sees it.
				if ($e->getReason() !== DbException::REASON_UNIQUE_CONSTRAINT_VIOLATION || $attempt >= self::MAX_ATTEMPTS) {
					throw $e;
				}
			} catch (\Throwable $e) {
				$this->db->rollBack();
				throw $e;
			}
		}
	}

	/**
	 * @param list<string> $add
	 * @param list<string> $remove
	 * @return array{tags: list<string>, revision: int, changed: bool}
	 */
	private function applyChangeInTransaction(string $userId, int $fileId, array $add, array $remove, int $now): array {
		$current = $this->getTags($userId, $fileId);
		$toAdd = array_values(array_diff($add, $current));
		$toRemove = array_values(array_intersect($remove, $current));

		if ($toAdd === [] && $toRemove === []) {
			return ['tags' => $current, 'revision' => $this->getFileRevision($userId, $fileId), 'changed' => false];
		}

		foreach ($toRemove as $tag) {
			$qb = $this->db->getQueryBuilder();
			$qb->delete(self::ASSIGNMENTS)
				->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
				->andWhere($qb->expr()->eq('file_id', $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT)))
				->andWhere($qb->expr()->eq('tag_hash', $qb->createNamedParameter($this->normalizer->hash($tag))));
			$qb->executeStatement();
		}
		foreach ($toAdd as $tag) {
			$qb = $this->db->getQueryBuilder();
			$qb->insert(self::ASSIGNMENTS)
				->values([
					'user_id' => $qb->createNamedParameter($userId),
					'file_id' => $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT),
					'tag' => $qb->createNamedParameter($tag),
					'tag_hash' => $qb->createNamedParameter($this->normalizer->hash($tag)),
					'tag_folded_hash' => $qb->createNamedParameter($this->normalizer->foldedHash($tag)),
				]);
			$qb->executeStatement();
		}

		$revision = $this->nextRevision($userId);
		$this->recordChange($userId, $fileId, $revision, $now);

		$tags = array_values(array_diff(array_merge($current, $toAdd), $toRemove));
		sort($tags, SORT_STRING);
		return ['tags' => $tags, 'revision' => $revision, 'changed' => true];
	}

	private function nextRevision(string $userId): int {
		$qb = $this->db->getQueryBuilder();
		$qb->update(self::COUNTERS)
			->set('revision', $qb->createFunction('revision + 1'))
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)));
		if ($qb->executeStatement() === 0) {
			$qb = $this->db->getQueryBuilder();
			$qb->insert(self::COUNTERS)
				->values([
					'user_id' => $qb->createNamedParameter($userId),
					'revision' => $qb->createNamedParameter(1, IQueryBuilder::PARAM_INT),
					'purged_revision' => $qb->createNamedParameter(0, IQueryBuilder::PARAM_INT),
				]);
			$qb->executeStatement();
			return 1;
		}
		return $this->getRevision($userId);
	}

	private function recordChange(string $userId, int $fileId, int $revision, int $now): void {
		$qb = $this->db->getQueryBuilder();
		$qb->update(self::CHANGES)
			->set('revision', $qb->createNamedParameter($revision, IQueryBuilder::PARAM_INT))
			->set('changed_at', $qb->createNamedParameter($now, IQueryBuilder::PARAM_INT))
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
			->andWhere($qb->expr()->eq('file_id', $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT)));
		if ($qb->executeStatement() === 0) {
			$qb = $this->db->getQueryBuilder();
			$qb->insert(self::CHANGES)
				->values([
					'user_id' => $qb->createNamedParameter($userId),
					'file_id' => $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT),
					'revision' => $qb->createNamedParameter($revision, IQueryBuilder::PARAM_INT),
					'changed_at' => $qb->createNamedParameter($now, IQueryBuilder::PARAM_INT),
				]);
			$qb->executeStatement();
		}
	}

	/** The latest revision handed out for the user, 0 if none. */
	public function getRevision(string $userId): int {
		return (int)($this->getCounter($userId)['revision'] ?? 0);
	}

	/** Change records up to this revision may have been purged. */
	public function getPurgedRevision(string $userId): int {
		return (int)($this->getCounter($userId)['purged_revision'] ?? 0);
	}

	/**
	 * @return array{revision: int|string, purged_revision: int|string}|null
	 */
	private function getCounter(string $userId): ?array {
		$qb = $this->db->getQueryBuilder();
		$qb->select('revision', 'purged_revision')
			->from(self::COUNTERS)
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)));
		$cursor = $qb->executeQuery();
		$row = $cursor->fetchAssociative();
		$cursor->closeCursor();
		return $row === false ? null : $row;
	}

	/** The revision of the file's latest tag change, 0 if its tags never changed. */
	public function getFileRevision(string $userId, int $fileId): int {
		$qb = $this->db->getQueryBuilder();
		$qb->select('revision')
			->from(self::CHANGES)
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
			->andWhere($qb->expr()->eq('file_id', $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT)));
		$cursor = $qb->executeQuery();
		$revision = $cursor->fetchOne();
		$cursor->closeCursor();
		return $revision === false ? 0 : (int)$revision;
	}

	/**
	 * @return list<array{fileId: int, revision: int}> ordered by revision
	 */
	public function getChanges(string $userId, int $since, int $limit): array {
		$qb = $this->db->getQueryBuilder();
		$qb->select('file_id', 'revision')
			->from(self::CHANGES)
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
			->andWhere($qb->expr()->gt('revision', $qb->createNamedParameter($since, IQueryBuilder::PARAM_INT)))
			->orderBy('revision', 'ASC')
			->setMaxResults($limit);
		$cursor = $qb->executeQuery();
		$changes = [];
		while ($row = $cursor->fetchAssociative()) {
			$changes[] = ['fileId' => (int)$row['file_id'], 'revision' => (int)$row['revision']];
		}
		$cursor->closeCursor();
		return $changes;
	}

	/**
	 * @return list<array{fileId: int, tag: string, foldedHash: string}>
	 */
	public function getAllAssignments(string $userId): array {
		$qb = $this->db->getQueryBuilder();
		$qb->select('file_id', 'tag', 'tag_folded_hash')
			->from(self::ASSIGNMENTS)
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
			->orderBy('file_id', 'ASC');
		$cursor = $qb->executeQuery();
		$assignments = [];
		while ($row = $cursor->fetchAssociative()) {
			$assignments[] = ['fileId' => (int)$row['file_id'], 'tag' => (string)$row['tag'], 'foldedHash' => (string)$row['tag_folded_hash']];
		}
		$cursor->closeCursor();
		return $assignments;
	}

	/**
	 * @return list<int> file IDs ordered ascending
	 */
	public function getFileIdsWithTag(string $userId, string $tag, bool $caseInsensitive): array {
		$qb = $this->db->getQueryBuilder();
		$qb->selectDistinct('file_id')
			->from(self::ASSIGNMENTS)
			->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)));
		if ($caseInsensitive) {
			$qb->andWhere($qb->expr()->eq('tag_folded_hash', $qb->createNamedParameter($this->normalizer->foldedHash($tag))));
		} else {
			$qb->andWhere($qb->expr()->eq('tag_hash', $qb->createNamedParameter($this->normalizer->hash($tag))));
		}
		$qb->orderBy('file_id', 'ASC');
		$cursor = $qb->executeQuery();
		$ids = array_map('intval', $cursor->fetchFirstColumn());
		$cursor->closeCursor();
		return $ids;
	}

	/** Removes all users' tags and change records of a file that no longer exists. */
	public function deleteFile(int $fileId): void {
		foreach ([self::ASSIGNMENTS, self::CHANGES] as $table) {
			$qb = $this->db->getQueryBuilder();
			$qb->delete($table)
				->where($qb->expr()->eq('file_id', $qb->createNamedParameter($fileId, IQueryBuilder::PARAM_INT)));
			$qb->executeStatement();
		}
	}

	public function deleteUser(string $userId): void {
		foreach ([self::ASSIGNMENTS, self::CHANGES, self::COUNTERS] as $table) {
			$qb = $this->db->getQueryBuilder();
			$qb->delete($table)
				->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)));
			$qb->executeStatement();
		}
	}

	/**
	 * Removes tags and change records of files that are no longer in the file cache.
	 *
	 * @return int number of removed files
	 */
	public function deleteMissingFiles(): int {
		$removed = 0;
		foreach ([self::ASSIGNMENTS, self::CHANGES] as $table) {
			$qb = $this->db->getQueryBuilder();
			$qb->selectDistinct('t.file_id')
				->from($table, 't')
				->leftJoin('t', 'filecache', 'f', $qb->expr()->eq('t.file_id', 'f.fileid'))
				->where($qb->expr()->isNull('f.fileid'));
			$cursor = $qb->executeQuery();
			$fileIds = array_map('intval', $cursor->fetchFirstColumn());
			$cursor->closeCursor();
			foreach ($fileIds as $fileId) {
				$this->deleteFile($fileId);
			}
			$removed += count($fileIds);
		}
		return $removed;
	}

	/**
	 * Removes change records of files without tags that are older than the given time.
	 *
	 * Clients that synced to a revision older than a purged record must sync again from revision 0.
	 *
	 * @return int number of removed records
	 */
	public function purgeTombstones(int $olderThan): int {
		$qb = $this->db->getQueryBuilder();
		$qb->select('c.user_id', 'c.file_id', 'c.revision')
			->from(self::CHANGES, 'c')
			->leftJoin('c', self::ASSIGNMENTS, 'a', $qb->expr()->andX(
				$qb->expr()->eq('a.user_id', 'c.user_id'),
				$qb->expr()->eq('a.file_id', 'c.file_id'),
			))
			->where($qb->expr()->lt('c.changed_at', $qb->createNamedParameter($olderThan, IQueryBuilder::PARAM_INT)))
			->andWhere($qb->expr()->isNull('a.id'));
		$cursor = $qb->executeQuery();
		/** @var array<string, int> $purgedRevision highest purged revision per user */
		$purgedRevision = [];
		$removed = 0;
		while ($row = $cursor->fetchAssociative()) {
			$userId = (string)$row['user_id'];
			$purgedRevision[$userId] = max($purgedRevision[$userId] ?? 0, (int)$row['revision']);
			$delete = $this->db->getQueryBuilder();
			$delete->delete(self::CHANGES)
				->where($delete->expr()->eq('user_id', $delete->createNamedParameter($userId)))
				->andWhere($delete->expr()->eq('file_id', $delete->createNamedParameter((int)$row['file_id'], IQueryBuilder::PARAM_INT)))
				->andWhere($delete->expr()->eq('revision', $delete->createNamedParameter((int)$row['revision'], IQueryBuilder::PARAM_INT)));
			$removed += $delete->executeStatement();
		}
		$cursor->closeCursor();

		foreach ($purgedRevision as $userId => $revision) {
			$qb = $this->db->getQueryBuilder();
			$qb->update(self::COUNTERS)
				->set('purged_revision', $qb->createNamedParameter($revision, IQueryBuilder::PARAM_INT))
				->where($qb->expr()->eq('user_id', $qb->createNamedParameter($userId)))
				->andWhere($qb->expr()->lt('purged_revision', $qb->createNamedParameter($revision, IQueryBuilder::PARAM_INT)));
			$qb->executeStatement();
		}
		return $removed;
	}
}
