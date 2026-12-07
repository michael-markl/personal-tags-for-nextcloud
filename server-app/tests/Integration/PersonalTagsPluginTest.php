<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Integration;

use OCA\DAV\Connector\Sabre\Directory;
use OCA\DAV\Connector\Sabre\File as DavFile;
use OCA\PersonalTags\Dav\PersonalTagsPlugin;
use OCP\IUser;
use OCP\IUserSession;
use PHPUnit\Framework\Attributes\Group;
use Sabre\DAV\PropFind;
use Sabre\DAV\Server;

#[Group('DB')]
class PersonalTagsPluginTest extends IntegrationTestCase {
	public function testPropertyHoldsTheUsersTagsAsJson(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$this->store->applyChange($alice, 4711, ['b', 'ä/"x"'], [], $this->now);
		$this->store->applyChange($bob, 4711, ['bob'], [], $this->now);

		$propFind = new PropFind('a.txt', [PersonalTagsPlugin::TAGS_PROPERTY]);
		$this->emitPropFind($alice, $propFind, $this->davFile(4711));

		$this->assertSame('["b","ä/\"x\""]', $propFind->get(PersonalTagsPlugin::TAGS_PROPERTY));
	}

	public function testUntaggedFileHasAnEmptyList(): void {
		$alice = $this->createUser('alice');
		$propFind = new PropFind('a.txt', [PersonalTagsPlugin::TAGS_PROPERTY]);
		$this->emitPropFind($alice, $propFind, $this->davFile(4712));

		$this->assertSame('[]', $propFind->get(PersonalTagsPlugin::TAGS_PROPERTY));
	}

	public function testPropertyIsNotAddedUnlessRequested(): void {
		$alice = $this->createUser('alice');
		$propFind = new PropFind('a.txt', ['{DAV:}getetag']);
		$this->emitPropFind($alice, $propFind, $this->davFile(4713));

		$this->assertNull($propFind->get(PersonalTagsPlugin::TAGS_PROPERTY));
	}

	public function testFolderListingPrefetchesChildren(): void {
		$alice = $this->createUser('alice');
		$this->store->applyChange($alice, 11, ['child'], [], $this->now);
		$directory = $this->createMock(Directory::class);
		$directory->method('getId')->willReturn(10);
		$directory->method('getPath')->willReturn('/dir');
		$directory->method('getChildren')->willReturn([$this->davFile(11)]);

		[$server] = $this->server($alice);
		$propFind = new PropFind('dir', [PersonalTagsPlugin::TAGS_PROPERTY], 1);
		$server->emit('preloadCollection', [$propFind, $directory]);
		// Changes after the prefetch are not visible within the same request.
		$this->store->applyChange($alice, 11, ['later'], [], $this->now);
		$childFind = new PropFind('dir/c', [PersonalTagsPlugin::TAGS_PROPERTY]);
		$server->emit('propFind', [$childFind, $this->davFile(11)]);

		$this->assertSame('["child"]', $childFind->get(PersonalTagsPlugin::TAGS_PROPERTY));
	}

	private function emitPropFind(string $userId, PropFind $propFind, DavFile $node): void {
		[$server] = $this->server($userId);
		$server->emit('propFind', [$propFind, $node]);
	}

	/** @return array{Server} */
	private function server(string $userId): array {
		$user = $this->createMock(IUser::class);
		$user->method('getUID')->willReturn($userId);
		$session = $this->createMock(IUserSession::class);
		$session->method('getUser')->willReturn($user);
		$server = new Server();
		(new PersonalTagsPlugin($this->store, $session))->initialize($server);
		return [$server];
	}

	private function davFile(int $fileId): DavFile {
		$node = $this->createMock(DavFile::class);
		$node->method('getId')->willReturn($fileId);
		return $node;
	}
}
