<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\BackgroundJob;

use OCA\PersonalTags\Db\TagStore;
use OCP\AppFramework\Utility\ITimeFactory;
use OCP\BackgroundJob\IJob;
use OCP\BackgroundJob\TimedJob;

/**
 * Removes tags of files that no longer exist and old change records of files without tags.
 *
 * Tags of files a user merely cannot access at the moment are kept: access can come back, for
 * example when an external storage is reachable again.
 */
class Cleanup extends TimedJob {
	public const TOMBSTONE_LIFETIME = 30 * 24 * 3600;

	public function __construct(
		ITimeFactory $time,
		private TagStore $store,
	) {
		parent::__construct($time);
		$this->setInterval(24 * 3600);
		$this->setTimeSensitivity(IJob::TIME_INSENSITIVE);
	}

	#[\Override]
	protected function run($argument): void {
		$this->store->deleteMissingFiles();
		$this->store->purgeTombstones($this->time->getTime() - self::TOMBSTONE_LIFETIME);
	}
}
