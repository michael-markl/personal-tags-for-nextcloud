<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 File tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\FileTags\AppInfo;

use OCA\Files\Event\LoadAdditionalScriptsEvent;
use OCA\FileTags\Capabilities;
use OCA\FileTags\Listener\CacheEntryRemovedListener;
use OCA\FileTags\Listener\LoadAdditionalScriptsListener;
use OCA\FileTags\Listener\UserDeletedListener;
use OCP\AppFramework\App;
use OCP\AppFramework\Bootstrap\IBootContext;
use OCP\AppFramework\Bootstrap\IBootstrap;
use OCP\AppFramework\Bootstrap\IRegistrationContext;
use OCP\Files\Cache\CacheEntryRemovedEvent;
use OCP\User\Events\UserDeletedEvent;

class Application extends App implements IBootstrap {
	public const APP_ID = 'file_tags';

	public function __construct() {
		parent::__construct(self::APP_ID);
	}

	#[\Override]
	public function register(IRegistrationContext $context): void {
		$context->registerCapability(Capabilities::class);
		$context->registerEventListener(CacheEntryRemovedEvent::class, CacheEntryRemovedListener::class);
		$context->registerEventListener(UserDeletedEvent::class, UserDeletedListener::class);
		$context->registerEventListener(LoadAdditionalScriptsEvent::class, LoadAdditionalScriptsListener::class);
	}

	#[\Override]
	public function boot(IBootContext $context): void {
	}
}
