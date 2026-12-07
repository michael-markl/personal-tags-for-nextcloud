<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

// Uses the Nextcloud coding standard from a server checkout (NEXTCLOUD_ROOT) or a local install.
$autoload = getenv('NEXTCLOUD_ROOT')
	? getenv('NEXTCLOUD_ROOT') . '/vendor-bin/cs-fixer/vendor/autoload.php'
	: __DIR__ . '/vendor/autoload.php';
require_once $autoload;

use Nextcloud\CodingStandard\Config;

$config = new Config();
$config->getFinder()
	->in([__DIR__ . '/lib', __DIR__ . '/tests', __DIR__ . '/templates']);

return $config;
