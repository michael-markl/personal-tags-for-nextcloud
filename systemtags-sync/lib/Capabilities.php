<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync;

use OCA\SystemTagsSync\Service\Repairer;
use OCP\Capabilities\ICapability;
use OCP\IGroupManager;
use OCP\IUserSession;

class Capabilities implements ICapability {
	public const API_VERSION = 1;

	public function __construct(
		private Repairer $repairer,
		private IUserSession $userSession,
		private IGroupManager $groupManager,
	) {
	}

	/**
	 * @return array{systemtags_sync: array{api-version: int, ready: bool, hidden-tags: bool}}
	 */
	#[\Override]
	public function getCapabilities(): array {
		$userId = $this->userSession->getUser()?->getUID();
		return [
			'systemtags_sync' => [
				'api-version' => self::API_VERSION,
				'ready' => $this->repairer->isReady(),
				'hidden-tags' => $userId !== null && $this->groupManager->isAdmin($userId),
			],
		];
	}
}
