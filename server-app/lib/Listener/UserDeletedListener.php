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
use OCP\User\Events\UserDeletedEvent;

/**
 * @template-implements IEventListener<UserDeletedEvent>
 */
class UserDeletedListener implements IEventListener {
	public function __construct(
		private TagStore $store,
	) {
	}

	#[\Override]
	public function handle(Event $event): void {
		if ($event instanceof UserDeletedEvent) {
			$this->store->deleteUser($event->getUser()->getUID());
		}
	}
}
