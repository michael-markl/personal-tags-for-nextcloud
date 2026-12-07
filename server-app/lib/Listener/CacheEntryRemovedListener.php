<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Listener;

use OCA\PersonalTags\Db\TagStore;
use OCP\EventDispatcher\Event;
use OCP\EventDispatcher\IEventListener;
use OCP\Files\Cache\CacheEntryRemovedEvent;

/**
 * Removes the tags of files that were deleted for good.
 *
 * Files in the trash bin keep their file ID and cache entry, so their tags survive until the
 * trash bin is emptied.
 *
 * @template-implements IEventListener<CacheEntryRemovedEvent>
 */
class CacheEntryRemovedListener implements IEventListener {
	public function __construct(
		private TagStore $store,
	) {
	}

	#[\Override]
	public function handle(Event $event): void {
		if ($event instanceof CacheEntryRemovedEvent) {
			$this->store->deleteFile($event->getFileId());
		}
	}
}
