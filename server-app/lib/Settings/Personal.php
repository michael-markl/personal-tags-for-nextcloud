<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Settings;

use OCA\PersonalTags\AppInfo\Application;
use OCA\PersonalTags\Service\SettingsService;
use OCP\AppFramework\Http\TemplateResponse;
use OCP\AppFramework\Services\IInitialState;
use OCP\IUserSession;
use OCP\Settings\ISettings;
use OCP\Util;

class Personal implements ISettings {
	public function __construct(
		private SettingsService $settings,
		private IInitialState $initialState,
		private IUserSession $userSession,
	) {
	}

	#[\Override]
	public function getForm(): TemplateResponse {
		$userId = $this->userSession->getUser()?->getUID() ?? '';
		$this->initialState->provideInitialState('choice', $this->settings->getUserChoice($userId));
		$this->initialState->provideInitialState('default', $this->settings->getDefault());
		Util::addScript(Application::APP_ID, Application::APP_ID . '-personal');
		Util::addStyle(Application::APP_ID, Application::APP_ID . '-personal');
		return new TemplateResponse(Application::APP_ID, 'personal');
	}

	#[\Override]
	public function getSection(): string {
		return 'additional';
	}

	#[\Override]
	public function getPriority(): int {
		return 50;
	}
}
