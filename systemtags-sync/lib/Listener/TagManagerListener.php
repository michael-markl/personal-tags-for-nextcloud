<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Listener;

use OCA\SystemTagsSync\Db\AssignmentMirror;
use OCA\SystemTagsSync\Service\Propagator;
use OCP\EventDispatcher\Event;
use OCP\EventDispatcher\IEventListener;
use OCP\SystemTag\ManagerEvent;

/**
 * Records renames, deletions and visibility changes of system tags for all files that carry them.
 *
 * @template-implements IEventListener<ManagerEvent>
 */
class TagManagerListener implements IEventListener {
	public function __construct(
		private AssignmentMirror $mirror,
		private Propagator $propagator,
	) {
	}

	#[\Override]
	public function handle(Event $event): void {
		if (!$event instanceof ManagerEvent) {
			return;
		}
		$tag = $event->getTag();
		$tagId = (int)$tag->getId();

		if ($event->getEvent() === ManagerEvent::EVENT_DELETE) {
			$this->propagator->propagate($this->mirror->filesForTag($tagId), !$tag->isUserVisible());
			$this->mirror->removeTag($tagId);
			return;
		}
		if ($event->getEvent() !== ManagerEvent::EVENT_UPDATE) {
			return;
		}

		$before = $event->getTagBefore();
		$fileIds = $this->mirror->filesForTag($tagId);
		if ($before->isUserVisible() !== $tag->isUserVisible()) {
			$this->propagator->propagate($fileIds, false);
			$this->propagator->propagate($fileIds, true);
		} elseif ($before->getName() !== $tag->getName()) {
			$this->propagator->propagate($fileIds, !$tag->isUserVisible());
		}
	}
}
