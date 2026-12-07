<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Migration;

use Closure;
use OCA\PersonalTags\Db\TagStore;
use OCP\DB\ISchemaWrapper;
use OCP\DB\Types;
use OCP\Migration\IOutput;
use OCP\Migration\SimpleMigrationStep;

class Version1000Date20261207000000 extends SimpleMigrationStep {
	#[\Override]
	public function changeSchema(IOutput $output, Closure $schemaClosure, array $options): ?ISchemaWrapper {
		/** @var ISchemaWrapper $schema */
		$schema = $schemaClosure();

		if (!$schema->hasTable(TagStore::ASSIGNMENTS)) {
			$table = $schema->createTable(TagStore::ASSIGNMENTS);
			$table->addColumn('id', Types::BIGINT, ['autoincrement' => true, 'notnull' => true, 'unsigned' => true]);
			$table->addColumn('user_id', Types::STRING, ['notnull' => true, 'length' => 64]);
			$table->addColumn('file_id', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			// Exact comparison is guaranteed by tag_hash, not by the column's collation.
			$table->addColumn('tag', Types::STRING, ['notnull' => true, 'length' => 255]);
			$table->addColumn('tag_hash', Types::STRING, ['notnull' => true, 'length' => 64]);
			// Case folding can lengthen a tag, so only its hash is stored.
			$table->addColumn('tag_folded_hash', Types::STRING, ['notnull' => true, 'length' => 64]);
			$table->setPrimaryKey(['id']);
			$table->addUniqueIndex(['user_id', 'file_id', 'tag_hash'], 'personal_tags_assign_uniq');
			$table->addIndex(['user_id', 'tag_hash'], 'personal_tags_assign_tag');
			$table->addIndex(['user_id', 'tag_folded_hash'], 'personal_tags_assign_fold');
			$table->addIndex(['file_id'], 'personal_tags_assign_file');
		}

		if (!$schema->hasTable(TagStore::CHANGES)) {
			$table = $schema->createTable(TagStore::CHANGES);
			$table->addColumn('id', Types::BIGINT, ['autoincrement' => true, 'notnull' => true, 'unsigned' => true]);
			$table->addColumn('user_id', Types::STRING, ['notnull' => true, 'length' => 64]);
			$table->addColumn('file_id', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->addColumn('revision', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->addColumn('changed_at', Types::BIGINT, ['notnull' => true, 'unsigned' => true]);
			$table->setPrimaryKey(['id']);
			$table->addUniqueIndex(['user_id', 'file_id'], 'personal_tags_changes_uniq');
			$table->addIndex(['user_id', 'revision'], 'personal_tags_changes_rev');
			$table->addIndex(['file_id'], 'personal_tags_changes_file');
		}

		if (!$schema->hasTable(TagStore::COUNTERS)) {
			$table = $schema->createTable(TagStore::COUNTERS);
			$table->addColumn('user_id', Types::STRING, ['notnull' => true, 'length' => 64]);
			$table->addColumn('revision', Types::BIGINT, ['notnull' => true, 'unsigned' => true, 'default' => 0]);
			$table->addColumn('purged_revision', Types::BIGINT, ['notnull' => true, 'unsigned' => true, 'default' => 0]);
			$table->setPrimaryKey(['user_id']);
		}

		return $schema;
	}
}
