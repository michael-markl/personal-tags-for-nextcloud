<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Service;

use OCP\App\IAppManager;
use Psr\Container\ContainerInterface;
use Psr\Log\LoggerInterface;

/**
 * Announces tag changes to the user's clients through notify_push, if it is installed.
 *
 * notify_push forwards events on its `notify_custom` channel to the target user's WebSocket
 * connections as the text `<message> <json body>`.
 */
class ChangeNotifier {
	public const MESSAGE = 'personal_tags_changed';
	private const QUEUE_CLASS = 'OCA\NotifyPush\Queue\IQueue';

	public function __construct(
		private IAppManager $appManager,
		private ContainerInterface $container,
		private LoggerInterface $logger,
	) {
	}

	public function isAvailable(): bool {
		return $this->appManager->isEnabledForAnyone('notify_push') && interface_exists(self::QUEUE_CLASS);
	}

	public function notify(string $userId, int $revision): void {
		if (!$this->isAvailable()) {
			return;
		}
		try {
			$queue = $this->container->get(self::QUEUE_CLASS);
			$queue->push('notify_custom', [
				'user' => $userId,
				'message' => self::MESSAGE,
				'body' => ['revision' => $revision],
			]);
		} catch (\Throwable $e) {
			// A failed push only delays clients until their next poll.
			$this->logger->warning('Cannot announce personal tag changes through notify_push', ['exception' => $e]);
		}
	}
}
