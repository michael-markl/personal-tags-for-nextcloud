<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\AppInfo;

use OCA\SystemTagsSync\Capabilities;
use OCA\SystemTagsSync\Listener\TagAssignmentListener;
use OCA\SystemTagsSync\Listener\TagManagerListener;
use OCP\AppFramework\App;
use OCP\AppFramework\Bootstrap\IBootContext;
use OCP\AppFramework\Bootstrap\IBootstrap;
use OCP\AppFramework\Bootstrap\IRegistrationContext;
use OCP\SystemTag\ManagerEvent;
use OCP\SystemTag\TagAssignedEvent;
use OCP\SystemTag\TagUnassignedEvent;

class Application extends App implements IBootstrap {
	public const APP_ID = 'systemtags_sync';

	public function __construct() {
		parent::__construct(self::APP_ID);
	}

	#[\Override]
	public function register(IRegistrationContext $context): void {
		$context->registerCapability(Capabilities::class);
		$context->registerEventListener(TagAssignedEvent::class, TagAssignmentListener::class);
		$context->registerEventListener(TagUnassignedEvent::class, TagAssignmentListener::class);
		// Tag renames and deletions are only announced with these named events.
		$context->registerEventListener(ManagerEvent::EVENT_UPDATE, TagManagerListener::class);
		$context->registerEventListener(ManagerEvent::EVENT_DELETE, TagManagerListener::class);
	}

	#[\Override]
	public function boot(IBootContext $context): void {
	}
}
