<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Tests\Unit;

use OCA\PersonalTags\Exception\InvalidTagException;
use OCA\PersonalTags\Service\TagNormalizer;
use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;

class TagNormalizerTest extends TestCase {
	private TagNormalizer $normalizer;

	protected function setUp(): void {
		$this->normalizer = new TagNormalizer();
	}

	public function testNormalizesToNfc(): void {
		$decomposed = "e\u{0301}cole";
		$this->assertSame("\u{00e9}cole", $this->normalizer->normalize($decomposed));
	}

	public function testKeepsCaseAndInnerCharacters(): void {
		$this->assertSame('R&D/2026; Q1', $this->normalizer->normalize('R&D/2026; Q1'));
		$this->assertSame('two  spaces', $this->normalizer->normalize('two  spaces'));
		// The reserved prefixes only matter at the start.
		$this->assertSame('not shared:here', $this->normalizer->normalize('not shared:here'));
		// Only the ASCII comma separates Linux tags.
		$this->assertSame("a\u{FF0C}b", $this->normalizer->normalize("a\u{FF0C}b"));
	}

	public function testAcceptsExactlyMaxBytes(): void {
		$tag = str_repeat('a', TagNormalizer::MAX_BYTES);
		$this->assertSame($tag, $this->normalizer->normalize($tag));
	}

	/** @return array<string, array{mixed}> */
	public static function invalidTags(): array {
		return [
			'empty' => [''],
			'not a string' => [42],
			'null' => [null],
			'too long' => [str_repeat('a', TagNormalizer::MAX_BYTES + 1)],
			'too long in multibyte characters' => [str_repeat("\u{00fc}", 128)],
			'line feed' => ["a\nb"],
			'carriage return' => ["a\rb"],
			'NUL' => ["a\0b"],
			'comma' => ['a,b'],
			'only a comma' => [','],
			'shared prefix' => ['shared:Work'],
			'hidden prefix' => ['hidden:Work'],
			'prefix in other case' => ['Shared:Work'],
			'invalid UTF-8' => ["\xff\xfe"],
			'leading space' => [' Work'],
			'trailing space' => ['Work '],
			'only a space' => [' '],
			'trailing tab' => ["Work\t"],
			'leading no-break space' => ["\u{00A0}Work"],
			'trailing ideographic space' => ["Work\u{3000}"],
			'trailing next line' => ["Work\u{0085}"],
		];
	}

	#[DataProvider('invalidTags')]
	public function testRejectsInvalidTags(mixed $tag): void {
		$this->expectException(InvalidTagException::class);
		$this->normalizer->normalize($tag);
	}

	public function testNormalizeAllRemovesDuplicatesAndSorts(): void {
		$this->assertSame(['B', 'a', "\u{00e9}"], $this->normalizer->normalizeAll(['a', 'B', "e\u{0301}", "\u{00e9}", 'a']));
	}

	public function testFoldedHashIgnoresCase(): void {
		$this->assertNotSame($this->normalizer->foldedHash('Work'), $this->normalizer->foldedHash('Worx'));
		$this->assertSame($this->normalizer->foldedHash('Work'), $this->normalizer->foldedHash('wORK'));
	}

	public function testFoldingUsesFullUnicodeCaseFolding(): void {
		$this->assertSame($this->normalizer->foldedHash('Straße'), $this->normalizer->foldedHash('STRASSE'));
		$this->assertSame($this->normalizer->foldedHash('ΣΊΣΥΦΟΣ'), $this->normalizer->foldedHash('σίσυφος'));
	}
}
