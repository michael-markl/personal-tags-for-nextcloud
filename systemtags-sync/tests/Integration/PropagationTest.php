<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Tests\Integration;

use PHPUnit\Framework\Attributes\Group;

#[Group('DB')]
class PropagationTest extends IntegrationTestCase {
	public function testAssigningAVisibleTagChangesTheFileAndItsAncestors(): void {
		$alice = $this->createUser('alice');
		$home = $this->userFolder($alice);
		$file = $home->newFolder('a')->newFolder('b')->newFile('c.txt', 'c');
		$sibling = $home->newFolder('other');
		$tag = $this->createTag('work');

		$this->assign($file, $tag);

		$value = $this->values($file)['etag'];
		$this->assertNotSame('', $value);
		$this->assertSame($value, $this->values($home->get('a/b'))['etag']);
		$this->assertSame($value, $this->values($home->get('a'))['etag']);
		$this->assertSame($value, $this->values($home)['etag']);
		$this->assertSame('', $this->values($sibling)['etag']);
		$this->assertSame('', $this->values($file)['hidden']);
		$this->assertSame([(int)$file->getId()], $this->mirror->filesForTag((int)$tag->getId()));
	}

	public function testEveryChangeGivesANewValue(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('work');

		$this->assign($file, $tag);
		$assigned = $this->values($file)['etag'];
		$this->unassign($file, $tag);
		$unassigned = $this->values($file)['etag'];

		$this->assertNotSame($assigned, $unassigned);
		$this->assertSame([], $this->mirror->filesForTag((int)$tag->getId()));
	}

	public function testHiddenTagsOnlyChangeTheHiddenValue(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('retention', false);

		$this->assign($file, $tag);

		$this->assertSame('', $this->values($file)['etag']);
		$this->assertNotSame('', $this->values($file)['hidden']);
		$this->assertNotSame('', $this->values($this->userFolder($alice))['hidden']);
	}

	public function testBulkAssignmentChangesAllFiles(): void {
		$alice = $this->createUser('alice');
		$home = $this->userFolder($alice);
		$one = $home->newFile('one.txt', '1');
		$two = $home->newFolder('sub')->newFile('two.txt', '2');
		$tag = $this->createTag('bulk');

		$this->objectMapper->setObjectIdsForTag($tag->getId(), 'files', [(string)$one->getId(), (string)$two->getId()]);

		$this->assertNotSame('', $this->values($one)['etag']);
		$this->assertNotSame('', $this->values($two)['etag']);
		$this->assertNotSame('', $this->values($home->get('sub'))['etag']);
		$this->assertEqualsCanonicalizing([(int)$one->getId(), (int)$two->getId()], $this->mirror->filesForTag((int)$tag->getId()));
	}

	public function testRenamingATagChangesItsFiles(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('before');
		$this->assign($file, $tag);
		$assigned = $this->values($file)['etag'];

		$this->tagManager->updateTag($tag->getId(), $tag->getName() . '-after', true, true, null);

		$this->assertNotSame($assigned, $this->values($file)['etag']);
		$this->assertSame('', $this->values($file)['hidden']);
	}

	public function testHidingATagChangesBothValues(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('switch');
		$this->assign($file, $tag);
		$assigned = $this->values($file);

		$this->tagManager->updateTag($tag->getId(), $tag->getName(), false, true, null);

		$this->assertNotSame($assigned['etag'], $this->values($file)['etag']);
		$this->assertNotSame($assigned['hidden'], $this->values($file)['hidden']);
	}

	public function testDeletingATagChangesItsFiles(): void {
		$alice = $this->createUser('alice');
		$file = $this->userFolder($alice)->newFile('x.txt', 'x');
		$tag = $this->createTag('gone');
		$this->assign($file, $tag);
		$assigned = $this->values($file)['etag'];

		$this->tagManager->deleteTags($tag->getId());

		$this->assertNotSame($assigned, $this->values($file)['etag']);
		$this->assertSame([], $this->mirror->filesForTag((int)$tag->getId()));
	}

	public function testChangesInsideASharedFolderReachTheSharedFolder(): void {
		$alice = $this->createUser('alice');
		$bob = $this->createUser('bob');
		$shared = $this->userFolder($alice)->newFolder('shared');
		$file = $shared->newFile('doc.txt', 'd');
		$this->shareFolder($shared, $alice, $bob);
		$tag = $this->createTag('work');

		$this->assign($file, $tag);

		$this->assertNotSame('', $this->values($shared)['etag']);
		$this->assertSame($this->values($file)['etag'], $this->values($shared)['etag']);
	}
}
