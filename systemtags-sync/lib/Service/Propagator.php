<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Service;

use OCA\SystemTagsSync\Db\EtagStore;
use OCP\DB\QueryBuilder\IQueryBuilder;
use OCP\IDBConnection;

/**
 * Gives files and all their ancestors in their storage a new system tag ETag.
 */
class Propagator {
	private const CHUNK = 1000;
	private const GROUP_FOLDERS = '__groupfolders';

	public function __construct(
		private IDBConnection $db,
		private EtagStore $store,
	) {
	}

	/**
	 * @param list<int> $fileIds
	 * @param bool $hidden whether a hidden tag changed, which only changes the hidden ETag
	 */
	public function propagate(array $fileIds, bool $hidden): void {
		$fileIds = array_values(array_unique($fileIds));
		if ($fileIds === []) {
			return;
		}

		$targets = [];
		/** @var array<int, array<string, true>> $ancestorsByStorage */
		$ancestorsByStorage = [];
		foreach (array_chunk($fileIds, self::CHUNK) as $chunk) {
			$qb = $this->db->getQueryBuilder();
			$qb->select('fileid', 'storage', 'path')
				->from('filecache')
				->where($qb->expr()->in('fileid', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_INT_ARRAY)));
			$cursor = $qb->executeQuery();
			while ($row = $cursor->fetchAssociative()) {
				$ancestors = self::ancestorPaths((string)$row['path']);
				if ($ancestors === null) {
					continue;
				}
				$targets[] = (int)$row['fileid'];
				foreach ($ancestors as $ancestor) {
					$ancestorsByStorage[(int)$row['storage']][$ancestor] = true;
				}
			}
			$cursor->closeCursor();
		}

		foreach ($ancestorsByStorage as $storageId => $paths) {
			$hashes = array_map('md5', array_map('strval', array_keys($paths)));
			foreach (array_chunk($hashes, self::CHUNK) as $chunk) {
				$qb = $this->db->getQueryBuilder();
				$qb->select('fileid')
					->from('filecache')
					->where($qb->expr()->eq('storage', $qb->createNamedParameter($storageId, IQueryBuilder::PARAM_INT)))
					->andWhere($qb->expr()->in('path_hash', $qb->createNamedParameter($chunk, IQueryBuilder::PARAM_STR_ARRAY)));
				$cursor = $qb->executeQuery();
				while (($fileId = $cursor->fetchOne()) !== false) {
					$targets[] = (int)$fileId;
				}
				$cursor->closeCursor();
			}
		}

		$this->store->bump($targets, $hidden);
	}

	/**
	 * The paths of a node's ancestors within its storage, from the storage root down.
	 *
	 * In the group folders' shared storage the walk ends at the folder's own root, so changes in
	 * different group folders do not update the same rows.
	 *
	 * @return list<string>|null null for nodes whose tags do not matter to clients (group folder versions and trash)
	 */
	public static function ancestorPaths(string $path): ?array {
		$groupFolderPrefix = self::GROUP_FOLDERS . '/';
		if (str_starts_with($path, $groupFolderPrefix . 'versions/') || str_starts_with($path, $groupFolderPrefix . 'trash/')) {
			return null;
		}
		if ($path === '') {
			return [];
		}

		$parts = explode('/', $path);
		array_pop($parts);
		$ancestors = [''];
		$current = '';
		foreach ($parts as $part) {
			$current = $current === '' ? $part : $current . '/' . $part;
			$ancestors[] = $current;
		}

		if (str_starts_with($path, $groupFolderPrefix)) {
			$ancestors = array_values(array_filter(
				$ancestors,
				static fn (string $ancestor): bool => $ancestor !== '' && $ancestor !== self::GROUP_FOLDERS,
			));
		}
		return $ancestors;
	}
}
