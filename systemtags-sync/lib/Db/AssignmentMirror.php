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
 * The app's copy of core's system tag assignments of files.
 *
 * Core deletes a tag's assignments before it announces the deletion, so this copy is the only way
 * to know which files lost the tag.
 */
class AssignmentMirror {
	public const TABLE = 'systemtags_sync_assignments';
	private const CHUNK = 1000;

	public function __construct(
		private IDBConnection $db,
	) {
	}

	/**
	 * @param list<int> $fileIds
	 * @param list<int> $tagIds
	 */
	public function add(array $fileIds, array $tagIds): void {
		foreach ($fileIds as $fileId) {
			foreach ($tagIds as $tagId) {
				$this->db->insertIgnoreConflict(self::TABLE, ['fileid' => $fileId, 'tagid' => $tagId]);
			}
		}
	}

	/**
	 * @param list<int> $fileIds
	 * @param list<int> $tagIds
	 */
	public function remove(array $fileIds, array $tagIds): void {
		if ($tagIds === []) {
			return;
		}
		foreach (array_chunk($fileIds, self::CHUNK) as $chunk) {
			$qb = $this->db->getQueryBuilder();
			$qb->delete(self::TABLE)
				->where($qb->expr()->in('fileid', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_INT_ARRAY)))
				->andWhere($qb->expr()->in('tagid', $qb->createNamedParameter($tagIds, IQueryBuilder::PARAM_INT_ARRAY)))
				->executeStatement();
		}
	}

	/** @return list<int> */
	public function filesForTag(int $tagId): array {
		$qb = $this->db->getQueryBuilder();
		$qb->select('fileid')
			->from(self::TABLE)
			->where($qb->expr()->eq('tagid', $qb->createNamedParameter($tagId, IQueryBuilder::PARAM_INT)));
		$cursor = $qb->executeQuery();
		$fileIds = [];
		while (($fileId = $cursor->fetchOne()) !== false) {
			$fileIds[] = (int)$fileId;
		}
		$cursor->closeCursor();
		return $fileIds;
	}

	public function removeTag(int $tagId): void {
		$qb = $this->db->getQueryBuilder();
		$qb->delete(self::TABLE)
			->where($qb->expr()->eq('tagid', $qb->createNamedParameter($tagId, IQueryBuilder::PARAM_INT)))
			->executeStatement();
	}

	/** @return list<int> */
	public function tagIds(): array {
		$qb = $this->db->getQueryBuilder();
		$qb->selectDistinct('tagid')->from(self::TABLE);
		$cursor = $qb->executeQuery();
		$tagIds = [];
		while (($tagId = $cursor->fetchOne()) !== false) {
			$tagIds[] = (int)$tagId;
		}
		$cursor->closeCursor();
		return $tagIds;
	}

	public function count(): int {
		$qb = $this->db->getQueryBuilder();
		$qb->select($qb->func()->count('*', 'count'))->from(self::TABLE);
		return (int)$qb->executeQuery()->fetchOne();
	}
}
