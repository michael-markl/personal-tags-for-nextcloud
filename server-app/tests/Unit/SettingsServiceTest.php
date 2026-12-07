<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Unit;

use OCA\PersonalTags\Service\SettingsService;
use OCP\Config\IUserConfig;
use OCP\IAppConfig;
use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;

class SettingsServiceTest extends TestCase {
	/** @return array<string, array{bool, string, bool}> */
	public static function combinations(): array {
		return [
			'follows default off' => [false, 'default', false],
			'follows default on' => [true, 'default', true],
			'user on overrides default off' => [false, 'on', true],
			'user off overrides default on' => [true, 'off', false],
			'unknown stored value follows default' => [true, 'bogus', true],
		];
	}

	#[DataProvider('combinations')]
	public function testEffectiveValue(bool $default, string $stored, bool $expected): void {
		$appConfig = $this->createMock(IAppConfig::class);
		$appConfig->method('getValueBool')->willReturn($default);
		$userConfig = $this->createMock(IUserConfig::class);
		$userConfig->method('getValueString')->willReturn($stored);

		$settings = new SettingsService($appConfig, $userConfig);
		$this->assertSame($expected, $settings->isCaseInsensitive('alice'));
	}

	public function testRejectsUnknownUserChoice(): void {
		$settings = new SettingsService($this->createMock(IAppConfig::class), $this->createMock(IUserConfig::class));
		$this->expectException(\InvalidArgumentException::class);
		$settings->setUserChoice('alice', 'maybe');
	}
}
