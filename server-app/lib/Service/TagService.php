<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Service;

use OCA\PersonalTags\Db\TagStore;
use OCA\PersonalTags\Exception\FileNotAccessibleException;
use OCA\PersonalTags\Exception\InvalidTagException;
use OCA\PersonalTags\Exception\RevisionPurgedException;
use OCP\AppFramework\Utility\ITimeFactory;
use OCP\Files\Folder;
use OCP\Files\IRootFolder;
use OCP\Files\Node;

/**
 * The tags of a user's files, with access checks before every read and write.
 */
class TagService {
	public const MAX_FILES_PER_REQUEST = 1000;
	/** Nextcloud's dispatcher rejects a `limit` parameter above 500. */
	public const MAX_PAGE_SIZE = 500;

	/** @var array<string, array<int, ?Node>> nodes resolved during the current call */
	private array $nodeCache = [];

	public function __construct(
		private TagStore $store,
		private TagNormalizer $normalizer,
		private IRootFolder $rootFolder,
		private ITimeFactory $timeFactory,
		private ChangeNotifier $notifier,
		private SettingsService $settings,
	) {
	}

	/**
	 * @return array{tags: list<string>, revision: int}
	 * @throws FileNotAccessibleException
	 */
	public function getPersonalTags(string $userId, int $fileId): array {
		$this->nodeCache = [];
		$this->requireNode($userId, $fileId);
		return [
			'tags' => $this->store->getTags($userId, $fileId),
			'revision' => $this->store->getFileRevision($userId, $fileId),
		];
	}

	/**
	 * Adds and removes tags of a file atomically.
	 *
	 * @param list<mixed> $add
	 * @param list<mixed> $remove
	 * @return array{tags: list<string>, revision: int}
	 * @throws InvalidTagException if a tag is invalid or both added and removed
	 * @throws FileNotAccessibleException
	 */
	public function changePersonalTags(string $userId, int $fileId, array $add, array $remove): array {
		$add = $this->normalizer->normalizeAll($add);
		$remove = $this->normalizer->normalizeAll($remove);
		if (array_intersect($add, $remove) !== []) {
			throw new InvalidTagException('A tag cannot be added and removed at the same time');
		}
		$this->nodeCache = [];
		$this->requireNode($userId, $fileId);

		$result = $this->store->applyChange($userId, $fileId, $add, $remove, $this->timeFactory->getTime());
		if ($result['changed']) {
			$this->notifier->notify($userId, $result['revision']);
		}
		return ['tags' => $result['tags'], 'revision' => $result['revision']];
	}

	/**
	 * @param list<int> $fileIds
	 * @return array<int, list<string>> tags of the accessible files among them; inaccessible files are left out
	 */
	public function getTagsForFiles(string $userId, array $fileIds): array {
		$this->nodeCache = [];
		if (count($fileIds) > self::MAX_FILES_PER_REQUEST) {
			throw new \InvalidArgumentException('At most ' . self::MAX_FILES_PER_REQUEST . ' files per request');
		}
		$accessible = array_values(array_filter($fileIds, fn (int $fileId): bool => $this->getNode($userId, $fileId) !== null));
		$tags = $this->store->getTagsForFiles($userId, $accessible);
		$result = [];
		foreach ($accessible as $fileId) {
			$result[$fileId] = $tags[$fileId] ?? [];
		}
		return $result;
	}

	/**
	 * The files whose tags changed after a revision, with their current tags.
	 *
	 * The feed covers the user's own tag data, also for files the user can no longer access,
	 * so clients learn about every change; it never contains other users' data.
	 *
	 * @return array{revision: int, hasMore: bool, changes: list<array{fileId: int, revision: int, tags: list<string>}>}
	 *                                                                                                                   revision: the revision to request the next page from
	 * @throws RevisionPurgedException if records after $since may be missing
	 */
	public function getChanges(string $userId, int $since, int $limit): array {
		$limit = max(1, min($limit, self::MAX_PAGE_SIZE));
		if ($since > 0 && $since < $this->store->getPurgedRevision($userId)) {
			throw new RevisionPurgedException();
		}
		$rows = $this->store->getChanges($userId, $since, $limit + 1);
		$hasMore = count($rows) > $limit;
		$rows = array_slice($rows, 0, $limit);
		$tags = $this->store->getTagsForFiles($userId, array_column($rows, 'fileId'));

		$changes = [];
		foreach ($rows as $row) {
			$changes[] = ['fileId' => $row['fileId'], 'revision' => $row['revision'], 'tags' => $tags[$row['fileId']] ?? []];
		}
		// Continue from the last returned revision, never from the counter: a change committed
		// between the two queries would otherwise be skipped.
		$next = $changes === [] ? $since : $changes[array_key_last($changes)]['revision'];
		return ['revision' => $next, 'hasMore' => $hasMore, 'changes' => $changes];
	}

	/**
	 * The tags that at least one file accessible to the user has.
	 *
	 * With case-insensitive display, variants that differ only in case form one entry, named
	 * after the variant on most files (ties: the first in byte order).
	 *
	 * @return list<array{name: string, count: int, variants: list<string>}> sorted by name
	 */
	public function getVisibleTags(string $userId): array {
		$this->nodeCache = [];
		$caseInsensitive = $this->settings->isCaseInsensitive($userId);

		/** @var array<string, array{files: array<int, true>, variants: array<string, int>}> $groups */
		$groups = [];
		foreach ($this->store->getAllAssignments($userId) as $assignment) {
			if ($this->getNode($userId, $assignment['fileId']) === null) {
				continue;
			}
			$key = $caseInsensitive ? $assignment['foldedHash'] : $this->normalizer->hash($assignment['tag']);
			$groups[$key]['files'][$assignment['fileId']] = true;
			$groups[$key]['variants'][$assignment['tag']] = ($groups[$key]['variants'][$assignment['tag']] ?? 0) + 1;
		}

		$result = [];
		foreach ($groups as $group) {
			$variants = $group['variants'];
			// Numeric tag names become integer keys, so compare as strings explicitly.
			uksort($variants, fn (int|string $a, int|string $b): int => ($variants[$b] <=> $variants[$a]) ?: strcmp((string)$a, (string)$b));
			$names = array_map('strval', array_keys($variants));
			$sorted = $names;
			sort($sorted, SORT_STRING);
			$result[] = ['name' => $names[0], 'count' => count($group['files']), 'variants' => $sorted];
		}
		usort($result, fn (array $a, array $b): int => strcmp($a['name'], $b['name']));
		return $result;
	}

	/**
	 * The accessible files with a tag, or any of its case variants with case-insensitive search.
	 *
	 * @return array{total: int, files: list<array<string, mixed>>}
	 * @throws InvalidTagException
	 */
	public function getFilesWithTag(string $userId, string $tag, int $limit, int $offset): array {
		$this->nodeCache = [];
		$tag = $this->normalizer->normalize($tag);
		$limit = max(1, min($limit, self::MAX_PAGE_SIZE));
		$offset = max(0, $offset);
		$caseInsensitive = $this->settings->isCaseInsensitive($userId);

		$nodes = [];
		foreach ($this->store->getFileIdsWithTag($userId, $tag, $caseInsensitive) as $fileId) {
			$node = $this->getNode($userId, $fileId);
			if ($node !== null) {
				$nodes[] = $node;
			}
		}
		$page = array_slice($nodes, $offset, $limit);
		$tags = $this->store->getTagsForFiles($userId, array_map(fn (Node $node): int => (int)$node->getId(), $page));
		$userFolder = $this->rootFolder->getUserFolder($userId);
		return [
			'total' => count($nodes),
			'files' => array_map(fn (Node $node): array => [
				'id' => (int)$node->getId(),
				'path' => $userFolder->getRelativePath($node->getPath()) ?? '',
				'name' => $node->getName(),
				'type' => $node instanceof Folder ? 'dir' : 'file',
				'mimetype' => $node->getMimetype(),
				'size' => (int)$node->getSize(),
				'mtime' => $node->getMTime(),
				'etag' => $node->getEtag(),
				'permissions' => $node->getPermissions(),
				'tags' => $tags[(int)$node->getId()] ?? [],
			], $page),
		];
	}

	/**
	 * @throws FileNotAccessibleException
	 */
	private function requireNode(string $userId, int $fileId): Node {
		$node = $this->getNode($userId, $fileId);
		if ($node === null) {
			throw new FileNotAccessibleException();
		}
		return $node;
	}

	private function getNode(string $userId, int $fileId): ?Node {
		if (!array_key_exists($fileId, $this->nodeCache[$userId] ?? [])) {
			try {
				$node = $this->rootFolder->getUserFolder($userId)->getFirstNodeById($fileId);
			} catch (\OCP\Files\NotPermittedException|\OCP\Files\NoUserException) {
				$node = null;
			}
			$this->nodeCache[$userId][$fileId] = $node;
		}
		return $this->nodeCache[$userId][$fileId];
	}
}
