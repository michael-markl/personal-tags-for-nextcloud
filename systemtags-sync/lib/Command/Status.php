<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Command;

use OCA\SystemTagsSync\Db\AssignmentMirror;
use OCA\SystemTagsSync\Db\EtagStore;
use OCA\SystemTagsSync\Service\Repairer;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Output\OutputInterface;

class Status extends Command {
	public function __construct(
		private Repairer $repairer,
		private AssignmentMirror $mirror,
		private EtagStore $store,
	) {
		parent::__construct();
	}

	#[\Override]
	protected function configure(): void {
		$this->setName('systemtags_sync:status')
			->setDescription('Show whether clients can rely on the system tag ETags');
	}

	#[\Override]
	protected function execute(InputInterface $input, OutputInterface $output): int {
		$lastRun = $this->repairer->lastRun();
		$output->writeln('Ready: ' . ($this->repairer->isReady() ? 'yes' : 'no, waiting for the first repair run'));
		$output->writeln('Last repair run: ' . ($lastRun > 0 ? date(DATE_ATOM, $lastRun) : 'never'));
		$output->writeln('Recorded assignments: ' . $this->mirror->count());
		$output->writeln('Nodes with ETags: ' . $this->store->count());
		return self::SUCCESS;
	}
}
