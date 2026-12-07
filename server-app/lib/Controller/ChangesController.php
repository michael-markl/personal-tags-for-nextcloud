<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Controller;

use OCA\PersonalTags\Exception\RevisionPurgedException;
use OCA\PersonalTags\Service\TagService;
use OCP\AppFramework\Http;
use OCP\AppFramework\Http\Attribute\ApiRoute;
use OCP\AppFramework\Http\Attribute\NoAdminRequired;
use OCP\AppFramework\Http\DataResponse;
use OCP\AppFramework\OCSController;
use OCP\IRequest;
use OCP\IUserSession;

class ChangesController extends OCSController {
	public function __construct(
		string $appName,
		IRequest $request,
		private TagService $tagService,
		private IUserSession $userSession,
	) {
		parent::__construct($appName, $request);
	}

	/**
	 * The files whose tags changed after a revision, with their current tags.
	 *
	 * Request again from the returned revision while hasMore is true. Revision 0 lists all files
	 * whose tags ever changed, which is a full sync.
	 *
	 * @param int $since the last revision the client has
	 * @param int $limit 1 to 500
	 *
	 * 200: changes returned
	 * 410: records after $since were purged; sync again from revision 0
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'GET', url: '/api/v1/changes')]
	public function index(int $since = 0, int $limit = 500): DataResponse {
		$userId = $this->userSession->getUser()?->getUID() ?? throw new \LogicException('No user');
		try {
			return new DataResponse($this->tagService->getChanges($userId, max(0, $since), $limit));
		} catch (RevisionPurgedException) {
			return new DataResponse(['message' => 'Revision too old, sync again from revision 0'], Http::STATUS_GONE);
		}
	}
}
