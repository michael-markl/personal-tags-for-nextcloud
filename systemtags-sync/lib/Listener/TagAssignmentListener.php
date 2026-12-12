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
use OCP\SystemTag\ISystemTagManager;
use OCP\SystemTag\TagAssignedEvent;
use OCP\SystemTag\TagNotFoundException;
use OCP\SystemTag\TagUnassignedEvent;

/**
 * Records assignments and removals of system tags on files.
 *
 * @template-implements IEventListener<TagAssignedEvent|TagUnassignedEvent>
 */
class TagAssignmentListener implements IEventListener {
	public function __construct(
		private ISystemTagManager $tagManager,
		private AssignmentMirror $mirror,
		private Propagator $propagator,
	) {
	}

	#[\Override]
	public function handle(Event $event): void {
		if (!$event instanceof TagAssignedEvent && !$event instanceof TagUnassignedEvent) {
			return;
		}
		if ($event->getObjectType() !== 'files') {
			return;
		}
		$fileIds = array_values(array_map('intval', $event->getObjectIds()));
		$tagIds = array_values(array_map('intval', $event->getTags()));
		if ($fileIds === [] || $tagIds === []) {
			return;
		}

		if ($event instanceof TagAssignedEvent) {
			$this->mirror->add($fileIds, $tagIds);
		} else {
			$this->mirror->remove($fileIds, $tagIds);
		}

		try {
			$tags = $this->tagManager->getTagsByIds(array_map('strval', $tagIds));
		} catch (TagNotFoundException) {
			$tags = [];
		}
		$visible = $tags === [];
		$hidden = $tags === [];
		foreach ($tags as $tag) {
			if ($tag->isUserVisible()) {
				$visible = true;
			} else {
				$hidden = true;
			}
		}
		if ($visible) {
			$this->propagator->propagate($fileIds, false);
		}
		if ($hidden) {
			$this->propagator->propagate($fileIds, true);
		}
	}
}
