<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 File tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\FileTags\Exception;

use RuntimeException;

/** The file does not exist or the user cannot access it; callers must not tell the two apart. */
class FileNotAccessibleException extends RuntimeException {
}
