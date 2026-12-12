<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Integration;

use OCA\PersonalTags\Exception\FileNotAccessibleException;
use OCA\PersonalTags\Exception\InvalidTagException;
use OCA\PersonalTags\Exception\RevisionPurgedException;
use OCP\Server;
use OCP\Share\IManager as IShareManager;
use PHPUnit\Framework\Attributes\Group;

#[Group('DB')]
class TagServiceTest extends IntegrationTestCase {
	public function testAddAndRemoveTags(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$service = $this->createTagService();

		$result = $service->changePersonalTags($alice, $file->getId(), ['Work', 'Ärger'], []);
		$this->assertSame(['Work', 'Ärger'], $result['tags']);
		$this->assertSame(1, $result['revision']);

		$result = $service->changePersonalTags($alice, $file->getId(), ['urgent'], ['Work']);
		$this->assertSame(['urgent', 'Ärger'], $result['tags']);
		$this->assertSame(2, $result['revision']);
		$this->assertSame(['tags' => ['urgent', 'Ärger'], 'revision' => 2], $service->getPersonalTags($alice, $file->getId()));
	}

	public function testTagsAreStoredCaseSensitively(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');

		$result = $this->createTagService()->changePersonalTags($alice, $file->getId(), ['Work', 'work', 'WORK'], []);

		$this->assertSame(['WORK', 'Work', 'work'], $result['tags']);
	}

	public function testRemovalMatchesTheExactTag(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $file->getId(), ['Work', 'work', 'Wörk'], []);

		$result = $service->changePersonalTags($alice, $file->getId(), [], ['work', 'Wörk']);

		$this->assertSame(['Work'], $result['tags']);
		$this->assertSame(['tags' => ['Work'], 'revision' => 2], $service->getPersonalTags($alice, $file->getId()));
	}

	public function testTagWithOuterWhitespaceIsRejected(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');

		$this->expectException(InvalidTagException::class);
		$this->createTagService()->changePersonalTags($alice, $file->getId(), ['Work '], []);
	}

	public function testUnchangedTagsDoNotCreateARevisionOrNotification(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $file->getId(), ['a'], []);

		$this->notifier->expects($this->never())->method('notify');
		$result = $service->changePersonalTags($alice, $file->getId(), ['a'], ['not-there']);

		$this->assertSame(['tags' => ['a'], 'revision' => 1], $result);
		$this->assertSame(1, $this->store->getRevision($alice));
	}

	public function testChangeNotifiesWithTheNewRevision(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');

		$this->notifier->expects($this->once())->method('notify')->with($alice, 1);
		$this->createTagService()->changePersonalTags($alice, $file->getId(), ['a'], []);
	}

	public function testTagBothAddedAndRemovedIsRejected(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');

		$this->expectException(InvalidTagException::class);
		$this->createTagService()->changePersonalTags($alice, $file->getId(), ['a'], ['a']);
	}

	public function testInvalidTagIsRejectedBeforeTheAccessCheck(): void {
		$alice = $this->createUser('alice');

		$this->expectException(InvalidTagException::class);
		$this->createTagService()->changePersonalTags($alice, 999_999_999, ["a\nb"], []);
	}

	public function testOtherUsersFilesAreNotAccessible(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$file = $this->createFile($bob, 'secret.txt');
		$service = $this->createTagService();

		try {
			$service->changePersonalTags($alice, $file->getId(), ['mine'], []);
			$this->fail('Tagging an inaccessible file must fail');
		} catch (FileNotAccessibleException) {
		}
		try {
			$service->getPersonalTags($alice, $file->getId());
			$this->fail('Reading tags of an inaccessible file must fail');
		} catch (FileNotAccessibleException) {
		}
		$this->assertSame([], $service->getTagsForFiles($alice, [$file->getId()]));
		$this->assertSame([], $this->store->getTags($alice, $file->getId()));
	}

	public function testNonexistentFileIsNotAccessible(): void {
		$alice = $this->createUser('alice');

		$this->expectException(FileNotAccessibleException::class);
		$this->createTagService()->getPersonalTags($alice, 999_999_999);
	}

	public function testTagsArePerUserOnSharedFiles(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$file = $this->createFile($alice, 'shared.txt');
		$this->shareWith($file, $alice, $bob);
		$service = $this->createTagService();

		$service->changePersonalTags($alice, $file->getId(), ['alice-tag'], []);
		$service->changePersonalTags($bob, $file->getId(), ['bob-tag'], []);

		$this->assertSame(['alice-tag'], $service->getPersonalTags($alice, $file->getId())['tags']);
		$this->assertSame(['bob-tag'], $service->getPersonalTags($bob, $file->getId())['tags']);
		$this->assertSame([$file->getId() => ['bob-tag']], $service->getTagsForFiles($bob, [$file->getId()]));
	}

	public function testChangeFeedPagesThroughChanges(): void {
		$alice = $this->createUser('alice');
		$files = [];
		foreach (['a', 'b', 'c'] as $name) {
			$files[$name] = $this->createFile($alice, $name . '.txt');
		}
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $files['a']->getId(), ['1'], []);
		$service->changePersonalTags($alice, $files['b']->getId(), ['2'], []);
		$service->changePersonalTags($alice, $files['c']->getId(), ['3'], []);
		$service->changePersonalTags($alice, $files['a']->getId(), ['1b'], []);

		$page = $service->getChanges($alice, 0, 2);
		$this->assertTrue($page['hasMore']);
		$this->assertSame([$files['b']->getId(), $files['c']->getId()], array_column($page['changes'], 'fileId'));
		$this->assertSame(3, $page['revision']);

		$page = $service->getChanges($alice, $page['revision'], 2);
		$this->assertFalse($page['hasMore']);
		$this->assertSame([['fileId' => $files['a']->getId(), 'revision' => 4, 'tags' => ['1', '1b']]], $page['changes']);

		$page = $service->getChanges($alice, 4, 2);
		$this->assertSame(['revision' => 4, 'hasMore' => false, 'changes' => []], $page);
	}

	public function testChangeFeedReportsRemovalOfTheLastTag(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $file->getId(), ['a'], []);

		$service->changePersonalTags($alice, $file->getId(), [], ['a']);

		$this->assertSame([['fileId' => $file->getId(), 'revision' => 2, 'tags' => []]], $service->getChanges($alice, 1, 10)['changes']);
	}

	public function testChangeFeedIsPerUser(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$file = $this->createFile($alice, 'a.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $file->getId(), ['a'], []);

		$this->assertSame([], $service->getChanges($bob, 0, 10)['changes']);
	}

	public function testPurgedTombstonesRequireAFullSync(): void {
		$alice = $this->createUser('alice');
		$kept = $this->createFile($alice, 'kept.txt');
		$untagged = $this->createFile($alice, 'untagged.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $untagged->getId(), ['x'], []);
		$service->changePersonalTags($alice, $untagged->getId(), [], ['x']);
		$service->changePersonalTags($alice, $kept->getId(), ['k'], []);

		$this->now += 100;
		$this->store->purgeTombstones($this->now);

		try {
			$service->getChanges($alice, 1, 10);
			$this->fail('A revision older than purged records must be refused');
		} catch (RevisionPurgedException) {
		}
		$this->assertSame([$kept->getId()], array_column($service->getChanges($alice, 0, 10)['changes'], 'fileId'));
		$this->assertSame([$kept->getId()], array_column($service->getChanges($alice, 2, 10)['changes'], 'fileId'));
	}

	public function testVisibleTagsLeaveOutInaccessibleFiles(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$file = $this->createFile($alice, 'shared.txt');
		$share = $this->shareWith($file, $alice, $bob);
		$own = $this->createFile($bob, 'own.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($bob, $file->getId(), ['from-share', 'both'], []);
		$service->changePersonalTags($bob, $own->getId(), ['both'], []);

		Server::get(IShareManager::class)->deleteShare($share);
		\OC_Util::tearDownFS();

		$this->assertSame([['name' => 'both', 'count' => 1, 'variants' => ['both']]], $this->createTagService()->getVisibleTags($bob));
		// The tags of the file are kept: access can come back.
		$this->assertSame(['both', 'from-share'], $this->store->getTags($bob, $file->getId()));
	}

	public function testVisibleTagsCaseSensitive(): void {
		$alice = $this->createUser('alice');
		$a = $this->createFile($alice, 'a.txt');
		$b = $this->createFile($alice, 'b.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $a->getId(), ['Work', '10'], []);
		$service->changePersonalTags($alice, $b->getId(), ['work', '9'], []);
		$this->settings->method('isCaseInsensitive')->willReturn(false);

		$this->assertSame([
			['name' => '10', 'count' => 1, 'variants' => ['10']],
			['name' => '9', 'count' => 1, 'variants' => ['9']],
			['name' => 'Work', 'count' => 1, 'variants' => ['Work']],
			['name' => 'work', 'count' => 1, 'variants' => ['work']],
		], $service->getVisibleTags($alice));
	}

	public function testVisibleTagsCaseInsensitiveGroupsVariants(): void {
		$alice = $this->createUser('alice');
		$a = $this->createFile($alice, 'a.txt');
		$b = $this->createFile($alice, 'b.txt');
		$c = $this->createFile($alice, 'c.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $a->getId(), ['work', 'Work'], []);
		$service->changePersonalTags($alice, $b->getId(), ['work'], []);
		$service->changePersonalTags($alice, $c->getId(), ['WORK', 'Straße'], []);
		$this->settings->method('isCaseInsensitive')->willReturn(true);

		$this->assertSame([
			['name' => 'Straße', 'count' => 1, 'variants' => ['Straße']],
			['name' => 'work', 'count' => 3, 'variants' => ['WORK', 'Work', 'work']],
		], $service->getVisibleTags($alice));
	}

	public function testFilesWithTag(): void {
		$alice = $this->createUser('alice');
		$a = $this->createFile($alice, 'a.txt');
		$this->rootFolder->getUserFolder($alice)->newFolder('dir');
		$b = $this->createFile($alice, 'dir/b.txt');
		$service = $this->createTagService();
		$service->changePersonalTags($alice, $a->getId(), ['Work'], []);
		$service->changePersonalTags($alice, $b->getId(), ['work'], []);

		$exact = $this->createTagService();
		$this->settings->method('isCaseInsensitive')->willReturnOnConsecutiveCalls(false, true, true);

		$result = $exact->getFilesWithTag($alice, 'work', 10, 0);
		$this->assertSame(1, $result['total']);
		$this->assertSame('/dir/b.txt', $result['files'][0]['path']);
		$this->assertSame(['work'], $result['files'][0]['tags']);

		$result = $exact->getFilesWithTag($alice, 'WORK', 10, 0);
		$this->assertSame(2, $result['total']);
		$this->assertSame(['/a.txt', '/dir/b.txt'], array_column($result['files'], 'path'));

		$result = $exact->getFilesWithTag($alice, 'WORK', 1, 1);
		$this->assertSame(2, $result['total']);
		$this->assertSame(['/dir/b.txt'], array_column($result['files'], 'path'));
	}

	public function testDeletedUserDataIsRemoved(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$this->createTagService()->changePersonalTags($alice, $file->getId(), ['a'], []);

		Server::get(\OCP\IUserManager::class)->get($alice)->delete();

		$this->assertSame([], $this->store->getTags($alice, $file->getId()));
		$this->assertSame(0, $this->store->getRevision($alice));
	}

	public function testTagsSurviveTheTrashBinAndGoWithPermanentDeletion(): void {
		$alice = $this->createUser('alice');
		// The trash bin acts for the logged-in user.
		self::loginAsUser($alice);
		$file = $this->createFile($alice, 'a.txt');
		$fileId = $file->getId();
		$this->createTagService()->changePersonalTags($alice, $fileId, ['a'], []);

		$this->assertTrue(Server::get(\OCP\App\IAppManager::class)->isEnabledForUser('files_trashbin'), 'The test needs the trash bin');
		$file->delete();
		$this->assertSame(['a'], $this->store->getTags($alice, $fileId), 'Tags of trashed files are kept');

		// Nextcloud 33 empties the logged-in user's trash bin; later versions take the user.
		if ((new \ReflectionMethod(\OCA\Files_Trashbin\Trashbin::class, 'deleteAll'))->getNumberOfParameters() === 0) {
			\OCA\Files_Trashbin\Trashbin::deleteAll();
		} else {
			\OCA\Files_Trashbin\Trashbin::deleteAll(Server::get(\OCP\IUserManager::class)->get($alice));
		}

		$this->assertSame([], $this->store->getTags($alice, $fileId));
	}

	public function testCleanupRemovesTagsOfMissingFiles(): void {
		$alice = $this->createUser('alice');
		$file = $this->createFile($alice, 'a.txt');
		$this->store->applyChange($alice, 987_654_321, ['ghost'], [], $this->now);
		$this->store->applyChange($alice, $file->getId(), ['real'], [], $this->now);

		$this->store->deleteMissingFiles();

		$this->assertSame([], $this->store->getTags($alice, 987_654_321));
		$this->assertSame(['real'], $this->store->getTags($alice, $file->getId()));
	}
}
