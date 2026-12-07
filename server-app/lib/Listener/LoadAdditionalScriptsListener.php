<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Listener;

use OCA\Files\Event\LoadAdditionalScriptsEvent;
use OCA\PersonalTags\AppInfo\Application;
use OCA\PersonalTags\Service\SettingsService;
use OCP\AppFramework\Services\IInitialState;
use OCP\EventDispatcher\Event;
use OCP\EventDispatcher\IEventListener;
use OCP\IUserSession;
use OCP\Util;

/**
 * Loads the Files app integration and passes it the user's case setting.
 *
 * @template-implements IEventListener<LoadAdditionalScriptsEvent>
 */
class LoadAdditionalScriptsListener implements IEventListener {
	public function __construct(
		private IInitialState $initialState,
		private SettingsService $settings,
		private IUserSession $userSession,
	) {
	}

	#[\Override]
	public function handle(Event $event): void {
		if (!$event instanceof LoadAdditionalScriptsEvent) {
			return;
		}
		$userId = $this->userSession->getUser()?->getUID();
		if ($userId !== null) {
			$this->initialState->provideInitialState('case-insensitive', $this->settings->isCaseInsensitive($userId));
		}
		Util::addInitScript(Application::APP_ID, Application::APP_ID . '-init');
		Util::addStyle(Application::APP_ID, Application::APP_ID . '-init');
	}
}
