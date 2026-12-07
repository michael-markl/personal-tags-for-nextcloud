<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Controller;

use OCA\PersonalTags\Exception\InvalidTagException;
use OCA\PersonalTags\Service\TagService;
use OCP\AppFramework\Http;
use OCP\AppFramework\Http\Attribute\ApiRoute;
use OCP\AppFramework\Http\Attribute\NoAdminRequired;
use OCP\AppFramework\Http\DataResponse;
use OCP\AppFramework\OCSController;
use OCP\IRequest;
use OCP\IUserSession;

class TagsController extends OCSController {
	public function __construct(
		string $appName,
		IRequest $request,
		private TagService $tagService,
		private IUserSession $userSession,
	) {
		parent::__construct($appName, $request);
	}

	/**
	 * The user's visible tags: those that at least one accessible file has.
	 *
	 * 200: tags returned, each with its number of files and its case variants
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'GET', url: '/api/v1/tags')]
	public function index(): DataResponse {
		return new DataResponse(['tags' => $this->tagService->getVisibleTags($this->userId())]);
	}

	/**
	 * The accessible files with a tag.
	 *
	 * The tag is a query parameter because tag names may contain slashes.
	 *
	 * @param string $tag the tag
	 * @param int $limit 1 to 500
	 * @param int $offset number of files to skip
	 *
	 * 200: files returned
	 * 400: invalid tag
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'GET', url: '/api/v1/tag-files')]
	public function files(string $tag = '', int $limit = 200, int $offset = 0): DataResponse {
		try {
			return new DataResponse($this->tagService->getFilesWithTag($this->userId(), $tag, $limit, $offset));
		} catch (InvalidTagException $e) {
			return new DataResponse(['message' => $e->getMessage()], Http::STATUS_BAD_REQUEST);
		}
	}

	private function userId(): string {
		return $this->userSession->getUser()?->getUID() ?? throw new \LogicException('No user');
	}
}
