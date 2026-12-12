<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\SystemTagsSync\Command;

use OCA\SystemTagsSync\Service\Repairer;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Output\OutputInterface;

class Repair extends Command {
	public function __construct(
		private Repairer $repairer,
	) {
		parent::__construct();
	}

	#[\Override]
	protected function configure(): void {
		$this->setName('systemtags_sync:repair')
			->setDescription('Compare the recorded system tag assignments with the current ones and record every difference');
	}

	#[\Override]
	protected function execute(InputInterface $input, OutputInterface $output): int {
		$differences = $this->repairer->run();
		$output->writeln("Recorded changes of $differences file(s).");
		return self::SUCCESS;
	}
}
