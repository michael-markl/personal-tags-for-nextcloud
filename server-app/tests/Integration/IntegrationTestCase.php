<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Integration;

use OCA\PersonalTags\Db\TagStore;
use OCA\PersonalTags\Service\ChangeNotifier;
use OCA\PersonalTags\Service\SettingsService;
use OCA\PersonalTags\Service\TagNormalizer;
use OCA\PersonalTags\Service\TagService;
use OCP\AppFramework\Utility\ITimeFactory;
use OCP\Files\File;
use OCP\Files\IRootFolder;
use OCP\IUserManager;
use OCP\Server;
use OCP\Share\IManager as IShareManager;
use OCP\Share\IShare;
use PHPUnit\Framework\MockObject\MockObject;
use Test\TestCase;

/**
 * Runs against a real Nextcloud instance and its database, with fresh users per test.
 *
 * Subclasses need #[Group('DB')] themselves: the server's TestCase only reads it from the concrete class.
 */
abstract class IntegrationTestCase extends TestCase {
	protected TagStore $store;
	protected TagNormalizer $normalizer;
	protected IRootFolder $rootFolder;
	protected ChangeNotifier&MockObject $notifier;
	protected SettingsService&MockObject $settings;
	protected int $now = 1_800_000_000;
	/** @var list<string> */
	private array $users = [];

	protected function setUp(): void {
		parent::setUp();
		$this->store = Server::get(TagStore::class);
		$this->normalizer = Server::get(TagNormalizer::class);
		$this->rootFolder = Server::get(IRootFolder::class);
		$this->notifier = $this->createMock(ChangeNotifier::class);
		$this->settings = $this->createMock(SettingsService::class);
	}

	protected function tearDown(): void {
		$userManager = Server::get(IUserManager::class);
		foreach ($this->users as $userId) {
			$userManager->get($userId)?->delete();
		}
		parent::tearDown();
	}

	protected function createTagService(): TagService {
		$timeFactory = $this->createMock(ITimeFactory::class);
		$timeFactory->method('getTime')->willReturnCallback(fn (): int => $this->now);
		return new TagService($this->store, $this->normalizer, $this->rootFolder, $timeFactory, $this->notifier, $this->settings);
	}

	protected function createUser(string $name): string {
		$userId = $name . '_' . bin2hex(random_bytes(4));
		Server::get(IUserManager::class)->createUser($userId, 'Secret-' . bin2hex(random_bytes(8)));
		$this->users[] = $userId;
		return $userId;
	}

	protected function createFile(string $userId, string $path, string $content = 'content'): File {
		return $this->rootFolder->getUserFolder($userId)->newFile($path, $content);
	}

	protected function shareWith(File $file, string $owner, string $recipient): IShare {
		$shareManager = Server::get(IShareManager::class);
		$share = $shareManager->newShare();
		$share->setNode($file)
			->setShareType(IShare::TYPE_USER)
			->setSharedWith($recipient)
			->setSharedBy($owner)
			->setPermissions(\OCP\Constants::PERMISSION_READ | \OCP\Constants::PERMISSION_UPDATE);
		$share = $shareManager->createShare($share);
		$share->setStatus(IShare::STATUS_ACCEPTED);
		return $shareManager->acceptShare($share, $recipient);
	}
}
