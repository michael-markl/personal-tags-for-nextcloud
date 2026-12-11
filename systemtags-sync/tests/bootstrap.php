<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

// The app may be linked into the server, so its own location says nothing about the server's.
$serverRoot = getenv('NEXTCLOUD_ROOT') ?: __DIR__ . '/../../..';
require_once $serverRoot . '/tests/bootstrap.php';

\OCP\Server::get(\OCP\App\IAppManager::class)->loadApp('systemtags_sync');
