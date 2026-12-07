<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags;

use OCA\PersonalTags\Service\ChangeNotifier;
use OCP\Capabilities\ICapability;

class Capabilities implements ICapability {
	public const API_VERSION = 1;

	public function __construct(
		private ChangeNotifier $notifier,
	) {
	}

	/**
	 * @return array{personal_tags: array{api-version: int, notify-push: bool, push-message: string}}
	 */
	#[\Override]
	public function getCapabilities(): array {
		return [
			'personal_tags' => [
				'api-version' => self::API_VERSION,
				'notify-push' => $this->notifier->isAvailable(),
				'push-message' => ChangeNotifier::MESSAGE,
			],
		];
	}
}
