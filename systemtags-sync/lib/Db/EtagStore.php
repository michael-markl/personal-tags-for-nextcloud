<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Db;

use OCP\DB\QueryBuilder\IQueryBuilder;
use OCP\IDBConnection;

/**
 * The system tag ETags of files and folders. A node without a row has empty values.
 */
class EtagStore {
	public const TABLE = 'systemtags_sync_etags';
	private const CHUNK = 1000;

	public function __construct(
		private IDBConnection $db,
	) {
	}

	/**
	 * Gives the nodes one new value in the column for visible or hidden tags.
	 *
	 * @param list<int> $fileIds
	 */
	public function bump(array $fileIds, bool $hidden): void {
		$fileIds = array_values(array_unique($fileIds));
		if ($fileIds === []) {
			return;
		}
		foreach ($fileIds as $fileId) {
			$this->db->insertIgnoreConflict(self::TABLE, ['fileid' => $fileId, 'etag' => '', 'hidden_etag' => '']);
		}
		$value = bin2hex(random_bytes(16));
		foreach (array_chunk($fileIds, self::CHUNK) as $chunk) {
			$qb = $this->db->getQueryBuilder();
			$qb->update(self::TABLE)
				->set($hidden ? 'hidden_etag' : 'etag', $qb->createNamedParameter($value))
				->where($qb->expr()->in('fileid', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_INT_ARRAY)))
				->executeStatement();
		}
	}

	/**
	 * @param list<int> $fileIds
	 * @return array<int, array{etag: string, hidden: string}> values of the nodes that have a row
	 */
	public function get(array $fileIds): array {
		$values = [];
		foreach (array_chunk(array_values(array_unique($fileIds)), self::CHUNK) as $chunk) {
			$qb = $this->db->getQueryBuilder();
			$qb->select('fileid', 'etag', 'hidden_etag')
				->from(self::TABLE)
				->where($qb->expr()->in('fileid', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_INT_ARRAY)));
			$cursor = $qb->executeQuery();
			while ($row = $cursor->fetchAssociative()) {
				$values[(int)$row['fileid']] = ['etag' => (string)$row['etag'], 'hidden' => (string)$row['hidden_etag']];
			}
			$cursor->closeCursor();
		}
		return $values;
	}

	/**
	 * Deletes the rows of nodes that are no longer in the file cache.
	 *
	 * @return int number of deleted rows
	 */
	public function deleteMissingFiles(): int {
		$deleted = 0;
		$last = 0;
		while (true) {
			$qb = $this->db->getQueryBuilder();
			$qb->select('e.fileid')
				->from(self::TABLE, 'e')
				->leftJoin('e', 'filecache', 'f', $qb->expr()->eq('e.fileid', 'f.fileid'))
				->where($qb->expr()->gt('e.fileid', $qb->createNamedParameter($last, IQueryBuilder::PARAM_INT)))
				->orderBy('e.fileid')
				->setMaxResults(self::CHUNK);
			$qb->selectAlias('f.fileid', 'existing');
			$cursor = $qb->executeQuery();
			$missing = [];
			$count = 0;
			while ($row = $cursor->fetchAssociative()) {
				$count++;
				$last = (int)$row['fileid'];
				if ($row['existing'] === null) {
					$missing[] = $last;
				}
			}
			$cursor->closeCursor();
			if ($missing !== []) {
				$delete = $this->db->getQueryBuilder();
				$delete->delete(self::TABLE)
					->where($delete->expr()->in('fileid', $delete->createNamedParameter($missing, IQueryBuilder::PARAM_INT_ARRAY)))
					->executeStatement();
				$deleted += count($missing);
			}
			if ($count < self::CHUNK) {
				return $deleted;
			}
		}
	}

	public function count(): int {
		$qb = $this->db->getQueryBuilder();
		$qb->select($qb->func()->count('*', 'count'))->from(self::TABLE);
		return (int)$qb->executeQuery()->fetchOne();
	}
}
