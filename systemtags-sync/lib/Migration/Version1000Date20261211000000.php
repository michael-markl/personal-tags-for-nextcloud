<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Migration;

use Closure;
use OCP\DB\ISchemaWrapper;
use OCP\DB\Types;
use OCP\Migration\IOutput;
use OCP\Migration\SimpleMigrationStep;

class Version1000Date20261211000000 extends SimpleMigrationStep {
	#[\Override]
	public function changeSchema(IOutput $output, Closure $schemaClosure, array $options): ?ISchemaWrapper {
		/** @var ISchemaWrapper $schema */
		$schema = $schemaClosure();

		if (!$schema->hasTable('systemtags_sync_etags')) {
			$table = $schema->createTable('systemtags_sync_etags');
			$table->addColumn('fileid', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->addColumn('etag', Types::STRING, ['notnull' => true, 'length' => 32, 'default' => '']);
			$table->addColumn('hidden_etag', Types::STRING, ['notnull' => true, 'length' => 32, 'default' => '']);
			$table->setPrimaryKey(['fileid'], 'stsync_etags_pk');
		}

		if (!$schema->hasTable('systemtags_sync_assignments')) {
			$table = $schema->createTable('systemtags_sync_assignments');
			$table->addColumn('fileid', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->addColumn('tagid', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->setPrimaryKey(['fileid', 'tagid'], 'stsync_assign_pk');
			$table->addIndex(['tagid'], 'stsync_assign_tag');
		}

		return $schema;
	}
}
