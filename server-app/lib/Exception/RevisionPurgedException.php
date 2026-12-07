<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 File tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\FileTags\Exception;

use RuntimeException;

/** The requested revision is older than purged change records; the client must sync from revision 0. */
class RevisionPurgedException extends RuntimeException {
}
