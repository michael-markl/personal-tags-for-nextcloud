<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Service;

use OCA\SystemTagsSync\AppInfo\Application;
use OCA\SystemTagsSync\Db\AssignmentMirror;
use OCA\SystemTagsSync\Db\EtagStore;
use OCP\AppFramework\Utility\ITimeFactory;
use OCP\IAppConfig;
use OCP\SystemTag\ISystemTagManager;
use OCP\SystemTag\ISystemTagObjectMapper;

/**
 * Brings the assignment mirror in line with core's assignments and propagates every difference.
 *
 * Catches changes the listeners missed: crashes, periods with the app disabled, direct database
 * edits. The first complete run fills the mirror and makes the app ready.
 */
class Repairer {
	public const CONFIG_READY = 'ready';
	public const CONFIG_LAST_RUN = 'last_repair';
	private const PAGE = 1000;

	public function __construct(
		private ISystemTagManager $tagManager,
		private ISystemTagObjectMapper $objectMapper,
		private AssignmentMirror $mirror,
		private EtagStore $store,
		private Propagator $propagator,
		private IAppConfig $appConfig,
		private ITimeFactory $timeFactory,
	) {
	}

	/**
	 * @return int number of files whose tags differed from the mirror
	 */
	public function run(): int {
		$differences = 0;
		$knownTags = [];
		foreach ($this->tagManager->getAllTags() as $tag) {
			$tagId = (int)$tag->getId();
			$knownTags[$tagId] = true;

			$actual = array_fill_keys($this->filesForTag((string)$tagId), true);
			$mirrored = array_fill_keys($this->mirror->filesForTag($tagId), true);
			$added = array_keys(array_diff_key($actual, $mirrored));
			$removed = array_keys(array_diff_key($mirrored, $actual));
			if ($added === [] && $removed === []) {
				continue;
			}
			$this->mirror->add($added, [$tagId]);
			$this->mirror->remove($removed, [$tagId]);
			$changed = array_merge($added, $removed);
			$this->propagator->propagate($changed, !$tag->isUserVisible());
			$differences += count($changed);
		}

		foreach ($this->mirror->tagIds() as $tagId) {
			if (isset($knownTags[$tagId])) {
				continue;
			}
			// Deleted while the app could not see it; its visibility is unknown.
			$fileIds = $this->mirror->filesForTag($tagId);
			$this->propagator->propagate($fileIds, false);
			$this->propagator->propagate($fileIds, true);
			$this->mirror->removeTag($tagId);
			$differences += count($fileIds);
		}

		$this->store->deleteMissingFiles();
		$this->appConfig->setValueBool(Application::APP_ID, self::CONFIG_READY, true);
		$this->appConfig->setValueInt(Application::APP_ID, self::CONFIG_LAST_RUN, $this->timeFactory->getTime());
		return $differences;
	}

	public function isReady(): bool {
		return $this->appConfig->getValueBool(Application::APP_ID, self::CONFIG_READY);
	}

	public function lastRun(): int {
		return $this->appConfig->getValueInt(Application::APP_ID, self::CONFIG_LAST_RUN);
	}

	/** @return list<int> */
	private function filesForTag(string $tagId): array {
		$fileIds = [];
		$offset = '';
		do {
			$page = $this->objectMapper->getObjectIdsForTags($tagId, 'files', self::PAGE, $offset);
			foreach ($page as $objectId) {
				$fileIds[] = (int)$objectId;
			}
			$offset = $page === [] ? $offset : (string)end($page);
		} while (count($page) === self::PAGE);
		return $fileIds;
	}
}
