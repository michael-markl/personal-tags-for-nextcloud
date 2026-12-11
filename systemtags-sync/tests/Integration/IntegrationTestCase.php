<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Tests\Integration;

use OCA\SystemTagsSync\Db\AssignmentMirror;
use OCA\SystemTagsSync\Db\EtagStore;
use OCP\Files\Folder;
use OCP\Files\IRootFolder;
use OCP\Files\Node;
use OCP\IUserManager;
use OCP\Server;
use OCP\Share\IManager as IShareManager;
use OCP\Share\IShare;
use OCP\SystemTag\ISystemTag;
use OCP\SystemTag\ISystemTagManager;
use OCP\SystemTag\ISystemTagObjectMapper;
use OCP\SystemTag\TagNotFoundException;
use Test\TestCase;

/**
 * Runs against a real Nextcloud instance and its database, with fresh users and tags per test.
 *
 * Subclasses need #[Group('DB')] themselves: the server's TestCase only reads it from the concrete class.
 */
abstract class IntegrationTestCase extends TestCase {
	protected IRootFolder $rootFolder;
	protected ISystemTagManager $tagManager;
	protected ISystemTagObjectMapper $objectMapper;
	protected EtagStore $store;
	protected AssignmentMirror $mirror;
	/** @var list<string> */
	private array $users = [];
	/** @var list<string> */
	private array $tags = [];

	protected function setUp(): void {
		parent::setUp();
		$this->rootFolder = Server::get(IRootFolder::class);
		$this->tagManager = Server::get(ISystemTagManager::class);
		$this->objectMapper = Server::get(ISystemTagObjectMapper::class);
		$this->store = Server::get(EtagStore::class);
		$this->mirror = Server::get(AssignmentMirror::class);
	}

	protected function tearDown(): void {
		foreach ($this->tags as $tagId) {
			try {
				$this->tagManager->deleteTags($tagId);
			} catch (TagNotFoundException) {
				// Deleted by the test itself.
			}
		}
		$userManager = Server::get(IUserManager::class);
		foreach ($this->users as $userId) {
			$userManager->get($userId)?->delete();
		}
		parent::tearDown();
	}

	protected function createUser(string $name): string {
		$userId = $name . '_' . bin2hex(random_bytes(4));
		Server::get(IUserManager::class)->createUser($userId, 'Secret-' . bin2hex(random_bytes(8)));
		$this->users[] = $userId;
		return $userId;
	}

	protected function createTag(string $name, bool $visible = true): ISystemTag {
		// Tag creation checks the session user's permission.
		$this->loginAsUser('admin');
		$tag = $this->tagManager->createTag($name . '_' . bin2hex(random_bytes(4)), $visible, true);
		$this->tags[] = $tag->getId();
		return $tag;
	}

	protected function userFolder(string $userId): Folder {
		return $this->rootFolder->getUserFolder($userId);
	}

	/** @return array{etag: string, hidden: string} */
	protected function values(Node $node): array {
		return $this->store->get([(int)$node->getId()])[(int)$node->getId()] ?? ['etag' => '', 'hidden' => ''];
	}

	protected function assign(Node $node, ISystemTag $tag): void {
		$this->objectMapper->assignTags((string)$node->getId(), 'files', $tag->getId());
	}

	protected function unassign(Node $node, ISystemTag $tag): void {
		$this->objectMapper->unassignTags((string)$node->getId(), 'files', $tag->getId());
	}

	protected function shareFolder(Folder $folder, string $owner, string $recipient): IShare {
		$shareManager = Server::get(IShareManager::class);
		$share = $shareManager->newShare();
		$share->setNode($folder)
			->setShareType(IShare::TYPE_USER)
			->setSharedWith($recipient)
			->setSharedBy($owner)
			->setPermissions(\OCP\Constants::PERMISSION_ALL);
		$share = $shareManager->createShare($share);
		$share->setStatus(IShare::STATUS_ACCEPTED);
		return $shareManager->acceptShare($share, $recipient);
	}
}
