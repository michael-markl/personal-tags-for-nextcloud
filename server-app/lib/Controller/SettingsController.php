<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Controller;

use OCA\PersonalTags\Service\SettingsService;
use OCP\AppFramework\Http;
use OCP\AppFramework\Http\Attribute\ApiRoute;
use OCP\AppFramework\Http\Attribute\NoAdminRequired;
use OCP\AppFramework\Http\DataResponse;
use OCP\AppFramework\OCSController;
use OCP\IRequest;
use OCP\IUserSession;

class SettingsController extends OCSController {
	public function __construct(
		string $appName,
		IRequest $request,
		private SettingsService $settings,
		private IUserSession $userSession,
	) {
		parent::__construct($appName, $request);
	}

	/**
	 * The case setting of the current user.
	 *
	 * 200: choice is "default", "on" or "off"; caseInsensitive is the effective value
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'GET', url: '/api/v1/settings')]
	public function get(): DataResponse {
		return new DataResponse($this->describe($this->userId()));
	}

	/**
	 * Choose whether search and display ignore case for the current user.
	 *
	 * @param string $choice "default", "on" or "off"
	 *
	 * 200: setting saved
	 * 400: unknown choice
	 */
	#[NoAdminRequired]
	#[ApiRoute(verb: 'PUT', url: '/api/v1/settings')]
	public function set(string $choice): DataResponse {
		if (!in_array($choice, SettingsService::USER_VALUES, true)) {
			return new DataResponse(['message' => 'Unknown choice'], Http::STATUS_BAD_REQUEST);
		}
		$userId = $this->userId();
		$this->settings->setUserChoice($userId, $choice);
		return new DataResponse($this->describe($userId));
	}

	/**
	 * Set the default for users who follow it. Admins only.
	 *
	 * @param bool $caseInsensitive the new default
	 *
	 * 200: default saved
	 */
	#[ApiRoute(verb: 'PUT', url: '/api/v1/settings/default')]
	public function setDefault(bool $caseInsensitive): DataResponse {
		$this->settings->setDefault($caseInsensitive);
		return new DataResponse(['default' => $this->settings->getDefault()]);
	}

	/** @return array{choice: string, default: bool, caseInsensitive: bool} */
	private function describe(string $userId): array {
		return [
			'choice' => $this->settings->getUserChoice($userId),
			'default' => $this->settings->getDefault(),
			'caseInsensitive' => $this->settings->isCaseInsensitive($userId),
		];
	}

	private function userId(): string {
		return $this->userSession->getUser()?->getUID() ?? throw new \LogicException('No user');
	}
}
