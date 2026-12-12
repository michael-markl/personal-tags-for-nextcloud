<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Tests\Integration;

use OCA\SystemTagsSync\Capabilities;
use OCA\SystemTagsSync\Service\Repairer;
use OCP\IDBConnection;
use OCP\Server;
use PHPUnit\Framework\Attributes\Group;

#[Group('DB')]
class RepairerTest extends IntegrationTestCase {
	public function testAnAssignmentTheAppMissedIsRecorded(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('missed');
		$this->insertMappingDirectly((int)$file->getId(), (int)$tag->getId());
		$this->assertSame('', $this->values($file)['etag']);

		$this->assertGreaterThanOrEqual(1, Server::get(Repairer::class)->run());

		$this->assertNotSame('', $this->values($file)['etag']);
		$this->assertSame([(int)$file->getId()], $this->mirror->filesForTag((int)$tag->getId()));
		$this->assertTrue(Server::get(Repairer::class)->isReady());
	}

	public function testARunWithoutDifferencesChangesNothing(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$this->assign($file, $this->createTag('stable'));
		Server::get(Repairer::class)->run();
		$before = $this->values($file);

		Server::get(Repairer::class)->run();

		$this->assertSame($before, $this->values($file));
	}

	public function testAMirroredTagThatVanishedIsRecordedAsRemoved(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$this->mirror->add([(int)$file->getId()], [987654321]);

		Server::get(Repairer::class)->run();

		$this->assertNotSame('', $this->values($file)['etag']);
		$this->assertNotSame('', $this->values($file)['hidden']);
		$this->assertSame([], $this->mirror->filesForTag(987654321));
	}

	public function testCapabilityShowsReadinessAndHiddenTagsForAdmins(): void {
		Server::get(Repairer::class)->run();
		$bob = $this->createUser('bob');

		$this->loginAsUser('admin');
		$admin = Server::get(Capabilities::class)->getCapabilities()['systemtags_sync'];
		$this->loginAsUser($bob);
		$user = Server::get(Capabilities::class)->getCapabilities()['systemtags_sync'];

		$this->assertSame(1, $admin['api-version']);
		$this->assertTrue($admin['ready']);
		$this->assertTrue($admin['hidden-tags']);
		$this->assertFalse($user['hidden-tags']);
	}

	private function insertMappingDirectly(int $fileId, int $tagId): void {
		$db = Server::get(IDBConnection::class);
		$qb = $db->getQueryBuilder();
		$qb->insert('systemtag_object_mapping')
			->values([
				'objectid' => $qb->createNamedParameter((string)$fileId),
				'objecttype' => $qb->createNamedParameter('files'),
				'systemtagid' => $qb->createNamedParameter($tagId),
			])
			->executeStatement();
	}
}
