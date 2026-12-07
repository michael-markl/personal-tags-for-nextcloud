<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Controller;

use OCA\PersonalTags\Exception\FileNotAccessibleException;
use OCA\PersonalTags\Exception\InvalidTagException;
use OCA\PersonalTags\Service\TagService;
use OCP\AppFramework\Http;
use OCP\AppFramework\Http\Attribute\ApiRoute;
use OCP\AppFramework\Http\Attribute\NoAdminRequired;
use OCP\AppFramework\Http\DataResponse;
use OCP\AppFramework\OCSController;
use OCP\IRequest;
use OCP\IUserSession;

class FilesController extends OCSController {
	public function __construct(
		string $appName,
		IRequest $request,
		private TagService $tagService,
		private IUserSession $userSession,
	) {
		parent::__construct($appName, $request);
	}

	/**
	 * The tags of a file and the revision of its latest tag change.
	 *
	 * 200: tags returned
	 * 404: file not found or not accessible
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'GET', url: '/api/v1/files/{fileId}/tags', requirements: ['fileId' => '\d+'])]
	public function get(int $fileId): DataResponse {
		try {
			return new DataResponse($this->tagService->getPersonalTags($this->userId(), $fileId));
		} catch (FileNotAccessibleException) {
			return new DataResponse(['message' => 'File not found'], Http::STATUS_NOT_FOUND);
		}
	}

	/**
	 * Add and remove tags of a file atomically.
	 *
	 * @param list<string> $add tags to add
	 * @param list<string> $remove tags to remove
	 *
	 * 200: tags changed; returns the resulting tags and revision
	 * 400: invalid tag, or a tag both added and removed
	 * 404: file not found or not accessible
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'PATCH', url: '/api/v1/files/{fileId}/tags', requirements: ['fileId' => '\d+'])]
	public function change(int $fileId, mixed $add = [], mixed $remove = []): DataResponse {
		if (!is_array($add) || !is_array($remove)) {
			return new DataResponse(['message' => 'add and remove must be lists of tags'], Http::STATUS_BAD_REQUEST);
		}
		try {
			return new DataResponse($this->tagService->changePersonalTags($this->userId(), $fileId, array_values($add), array_values($remove)));
		} catch (InvalidTagException $e) {
			return new DataResponse(['message' => $e->getMessage()], Http::STATUS_BAD_REQUEST);
		} catch (FileNotAccessibleException) {
			return new DataResponse(['message' => 'File not found'], Http::STATUS_NOT_FOUND);
		}
	}

	/**
	 * The tags of several files; files that are not accessible are left out.
	 *
	 * @param list<int> $fileIds at most 1000
	 *
	 * 200: tags returned, keyed by file ID
	 * 400: invalid file IDs or too many
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'POST', url: '/api/v1/files/tags')]
	public function getMany(mixed $fileIds = []): DataResponse {
		if (!is_array($fileIds)) {
			return new DataResponse(['message' => 'fileIds must be a list'], Http::STATUS_BAD_REQUEST);
		}
		$ids = [];
		foreach ($fileIds as $fileId) {
			if (!is_numeric($fileId) || (int)$fileId <= 0) {
				return new DataResponse(['message' => 'Invalid file ID'], Http::STATUS_BAD_REQUEST);
			}
			$ids[] = (int)$fileId;
		}
		try {
			$tags = $this->tagService->getTagsForFiles($this->userId(), $ids);
		} catch (\InvalidArgumentException $e) {
			return new DataResponse(['message' => $e->getMessage()], Http::STATUS_BAD_REQUEST);
		}
		$files = [];
		foreach ($tags as $fileId => $personalTags) {
			$files[] = ['fileId' => $fileId, 'tags' => $personalTags];
		}
		return new DataResponse(['files' => $files]);
	}

	private function userId(): string {
		// NoAdminRequired routes are only reachable by logged-in users.
		return $this->userSession->getUser()?->getUID() ?? throw new \LogicException('No user');
	}
}
