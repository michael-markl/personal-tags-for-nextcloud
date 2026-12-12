<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Tests\Integration;

use OCA\SystemTagsSync\Dav\SystemTagsEtagPlugin;
use OCP\Files\Mount\IMountManager;
use OCP\IGroupManager;
use OCP\IUserSession;
use OCP\Server;
use PHPUnit\Framework\Attributes\Group;

#[Group('DB')]
class SystemTagsEtagPluginTest extends IntegrationTestCase {
	public function testAFileHasItsOwnValue(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$this->assertSame('', $this->plugin()->valueFor($file, false));

		$this->assign($file, $this->createTag('work'));

		$this->assertSame($this->values($file)['etag'], $this->plugin()->valueFor($file, false));
	}

	public function testATagChangeInAReceivedShareChangesTheRecipientsRoot(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$carol = $this->createUser('carol');
		$shared = $this->userFolder($alice)->newFolder('shared');
		$file = $shared->newFile('doc.txt', 'd');
		$this->shareFolder($shared, $alice, $bob);
		$this->userFolder($carol)->newFile('own.txt', 'o');

		$this->loginAsUser($bob);
		$bobRoot = $this->userFolder($bob);
		$this->loginAsUser($carol);
		$carolRoot = $this->userFolder($carol);
		$bobBefore = $this->plugin()->valueFor($bobRoot, false);
		$carolBefore = $this->plugin()->valueFor($carolRoot, false);

		$this->assign($file, $this->createTag('work'));

		$this->assertNotSame($bobBefore, $this->plugin()->valueFor($this->userFolder($bob), false));
		$this->assertSame($carolBefore, $this->plugin()->valueFor($this->userFolder($carol), false));
	}

	public function testTheValueIsStableWithoutChanges(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$this->shareFolder($this->userFolder($alice)->newFolder('shared'), $alice, $bob);
		$this->loginAsUser($bob);

		$this->assertSame(
			$this->plugin()->valueFor($this->userFolder($bob), false),
			$this->plugin()->valueFor($this->userFolder($bob), false),
		);
	}

	private function plugin(): SystemTagsEtagPlugin {
		// A new plugin per request, as each request has its own.
		return new SystemTagsEtagPlugin(
			$this->store,
			Server::get(IMountManager::class),
			Server::get(IUserSession::class),
			Server::get(IGroupManager::class),
		);
	}
}
