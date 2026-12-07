<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Integration;

use OCA\PersonalTags\Controller\ChangesController;
use OCA\PersonalTags\Controller\FilesController;
use OCA\PersonalTags\Controller\SettingsController;
use OCA\PersonalTags\Controller\TagsController;
use OCA\PersonalTags\Service\SettingsService;
use OCP\AppFramework\Http;
use OCP\IRequest;
use OCP\IUser;
use OCP\IUserSession;
use PHPUnit\Framework\Attributes\Group;

#[Group('DB')]
class ControllerTest extends IntegrationTestCase {
	private string $alice;
	private IUserSession $session;

	protected function setUp(): void {
		parent::setUp();
		$this->alice = $this->createUser('alice');
		$user = $this->createMock(IUser::class);
		$user->method('getUID')->willReturn($this->alice);
		$this->session = $this->createMock(IUserSession::class);
		$this->session->method('getUser')->willReturn($user);
	}

	private function files(): FilesController {
		return new FilesController('personal_tags', $this->createMock(IRequest::class), $this->createTagService(), $this->session);
	}

	public function testChangeAndGet(): void {
		$file = $this->createFile($this->alice, 'a.txt');

		$response = $this->files()->change($file->getId(), ['b', 'a'], []);
		$this->assertSame(Http::STATUS_OK, $response->getStatus());
		$this->assertSame(['tags' => ['a', 'b'], 'revision' => 1], $response->getData());

		$this->assertSame(['tags' => ['a', 'b'], 'revision' => 1], $this->files()->get($file->getId())->getData());
	}

	public function testInvalidRequestsAreBadRequests(): void {
		$file = $this->createFile($this->alice, 'a.txt');

		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->change($file->getId(), 'a', [])->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->change($file->getId(), [''], [])->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->change($file->getId(), ['a'], ['a'])->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->getMany('1')->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->getMany(['x'])->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $this->files()->getMany(range(1, 1001))->getStatus());
	}

	public function testInaccessibleFilesAreNotFound(): void {
		$bob = $this->createUser('bob');
		$file = $this->createFile($bob, 'b.txt');

		$this->assertSame(Http::STATUS_NOT_FOUND, $this->files()->get($file->getId())->getStatus());
		$this->assertSame(Http::STATUS_NOT_FOUND, $this->files()->change($file->getId(), ['x'], [])->getStatus());
		$this->assertSame(['files' => []], $this->files()->getMany([$file->getId()])->getData());
	}

	public function testGetManyListsAccessibleFiles(): void {
		$a = $this->createFile($this->alice, 'a.txt');
		$b = $this->createFile($this->alice, 'b.txt');
		$this->files()->change($a->getId(), ['x'], []);

		$this->assertSame(
			['files' => [['fileId' => $a->getId(), 'tags' => ['x']], ['fileId' => $b->getId(), 'tags' => []]]],
			$this->files()->getMany([$a->getId(), (string)$b->getId()])->getData(),
		);
	}

	public function testChangesAndPurgedRevision(): void {
		$file = $this->createFile($this->alice, 'a.txt');
		$this->files()->change($file->getId(), ['x'], []);
		$this->files()->change($file->getId(), [], ['x']);
		$changes = new ChangesController('personal_tags', $this->createMock(IRequest::class), $this->createTagService(), $this->session);

		$response = $changes->index(0, 10);
		$this->assertSame(Http::STATUS_OK, $response->getStatus());
		$this->assertSame(2, $response->getData()['revision']);

		$this->store->purgeTombstones($this->now + 1);
		$this->assertSame(Http::STATUS_GONE, $changes->index(1, 10)->getStatus());
	}

	public function testTagsAndTagFiles(): void {
		$file = $this->createFile($this->alice, 'a.txt');
		$this->files()->change($file->getId(), ['x/y'], []);
		$tags = new TagsController('personal_tags', $this->createMock(IRequest::class), $this->createTagService(), $this->session);

		$this->assertSame([['name' => 'x/y', 'count' => 1, 'variants' => ['x/y']]], $tags->index()->getData()['tags']);
		$this->assertSame(1, $tags->files('x/y')->getData()['total']);
		$this->assertSame(Http::STATUS_BAD_REQUEST, $tags->files('')->getStatus());
	}

	public function testSettings(): void {
		$settings = $this->createMock(SettingsService::class);
		$settings->method('getUserChoice')->willReturn('on');
		$settings->method('getDefault')->willReturn(false);
		$settings->method('isCaseInsensitive')->willReturn(true);
		$settings->expects($this->once())->method('setUserChoice')->with($this->alice, 'on');
		$controller = new SettingsController('personal_tags', $this->createMock(IRequest::class), $settings, $this->session);

		$this->assertSame(['choice' => 'on', 'default' => false, 'caseInsensitive' => true], $controller->get()->getData());
		$this->assertSame(Http::STATUS_OK, $controller->set('on')->getStatus());
		$this->assertSame(Http::STATUS_BAD_REQUEST, $controller->set('maybe')->getStatus());
	}
}
