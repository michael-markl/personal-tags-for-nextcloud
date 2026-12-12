<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Tests\Unit;

use OCA\SystemTagsSync\Service\Propagator;
use PHPUnit\Framework\TestCase;

class AncestorPathsTest extends TestCase {
	public function testHomeStorageWalksUpToTheStorageRoot(): void {
		$this->assertSame(['', 'files', 'files/a', 'files/a/b'], Propagator::ancestorPaths('files/a/b/c.txt'));
		$this->assertSame([''], Propagator::ancestorPaths('files'));
		$this->assertSame([], Propagator::ancestorPaths(''));
	}

	public function testGroupFoldersStopAtTheFolderRoot(): void {
		$this->assertSame(['__groupfolders/3', '__groupfolders/3/sub'], Propagator::ancestorPaths('__groupfolders/3/sub/x.txt'));
		$this->assertSame([], Propagator::ancestorPaths('__groupfolders/3'));
	}

	public function testGroupFolderVersionsAndTrashAreIgnored(): void {
		$this->assertNull(Propagator::ancestorPaths('__groupfolders/versions/3/12/1700000000'));
		$this->assertNull(Propagator::ancestorPaths('__groupfolders/trash/3/x.txt.d1700000000'));
	}

	public function testNamesThatOnlyStartLikeGroupFoldersAreOrdinary(): void {
		$this->assertSame(['', '__groupfolders-old'], Propagator::ancestorPaths('__groupfolders-old/x.txt'));
	}
}
