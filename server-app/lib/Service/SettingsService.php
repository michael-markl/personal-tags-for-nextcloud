<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Service;

use OCA\PersonalTags\AppInfo\Application;
use OCP\Config\IUserConfig;
use OCP\IAppConfig;

/**
 * Whether search and display of tags in the web interface ignore case.
 *
 * Admins set the default; each user may follow it or choose on or off.
 */
class SettingsService {
	public const KEY_DEFAULT = 'case_insensitive_default';
	public const KEY_USER = 'case_insensitive';
	public const USER_DEFAULT = 'default';
	public const USER_ON = 'on';
	public const USER_OFF = 'off';
	public const USER_VALUES = [self::USER_DEFAULT, self::USER_ON, self::USER_OFF];

	public function __construct(
		private IAppConfig $appConfig,
		private IUserConfig $userConfig,
	) {
	}

	public function getDefault(): bool {
		return $this->appConfig->getValueBool(Application::APP_ID, self::KEY_DEFAULT, false);
	}

	public function setDefault(bool $caseInsensitive): void {
		$this->appConfig->setValueBool(Application::APP_ID, self::KEY_DEFAULT, $caseInsensitive);
	}

	/** @return self::USER_* */
	public function getUserChoice(string $userId): string {
		$value = $this->userConfig->getValueString($userId, Application::APP_ID, self::KEY_USER, self::USER_DEFAULT);
		return in_array($value, self::USER_VALUES, true) ? $value : self::USER_DEFAULT;
	}

	public function setUserChoice(string $userId, string $choice): void {
		if (!in_array($choice, self::USER_VALUES, true)) {
			throw new \InvalidArgumentException('Unknown choice: ' . $choice);
		}
		$this->userConfig->setValueString($userId, Application::APP_ID, self::KEY_USER, $choice);
	}

	public function isCaseInsensitive(string $userId): bool {
		return match ($this->getUserChoice($userId)) {
			self::USER_ON => true,
			self::USER_OFF => false,
			default => $this->getDefault(),
		};
	}
}
