<?php

declare(strict_types=1);

/**
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

namespace OCA\PersonalTags\Service;

use Normalizer;
use OCA\PersonalTags\Exception\InvalidTagException;

/**
 * Validates tag names and derives the key used for case-insensitive matching.
 */
class TagNormalizer {
	public const MAX_BYTES = 255;
	/** Prefixes that mark system tags in local file managers, see doc/systemtags-sync.md. */
	public const RESERVED_PREFIXES = ['shared:', 'hidden:'];

	/**
	 * @return string the tag in Unicode NFC
	 * @throws InvalidTagException if the tag is empty, too long, not UTF-8, starts or ends with whitespace, contains a line break, NUL or comma, or starts with a reserved prefix
	 */
	public function normalize(mixed $tag): string {
		if (!is_string($tag) || $tag === '') {
			throw new InvalidTagException('A tag must be a non-empty string');
		}
		if (!mb_check_encoding($tag, 'UTF-8')) {
			throw new InvalidTagException('A tag must be valid UTF-8');
		}
		$normalized = Normalizer::normalize($tag, Normalizer::FORM_C);
		if ($normalized === false) {
			throw new InvalidTagException('A tag must be valid Unicode');
		}
		if (strlen($normalized) > self::MAX_BYTES) {
			throw new InvalidTagException('A tag must not be longer than ' . self::MAX_BYTES . ' bytes');
		}
		// Linux file managers trim tags, and MySQL ignores trailing spaces when comparing.
		if ($this->hasOuterWhitespace($normalized)) {
			throw new InvalidTagException('A tag must not start or end with whitespace');
		}
		if (strpbrk($normalized, "\n\r\0") !== false) {
			throw new InvalidTagException('A tag must not contain line breaks or NUL');
		}
		// Linux file managers store tags as a comma-separated list.
		if (str_contains($normalized, ',')) {
			throw new InvalidTagException('A tag must not contain commas');
		}
		foreach (self::RESERVED_PREFIXES as $prefix) {
			if (str_starts_with(mb_strtolower($normalized), $prefix)) {
				throw new InvalidTagException('A tag must not start with "' . $prefix . '", which marks system tags in file managers');
			}
		}
		return $normalized;
	}

	/**
	 * @param list<mixed> $tags
	 * @return list<string> normalized, without duplicates, sorted by byte value
	 */
	public function normalizeAll(array $tags): array {
		$result = array_values(array_unique(array_map($this->normalize(...), $tags)));
		sort($result, SORT_STRING);
		return $result;
	}

	/**
	 * Whitespace here is what Qt's QString::trimmed() removes: ASCII whitespace, U+0085 and Unicode separators.
	 */
	private function hasOuterWhitespace(string $tag): bool {
		return preg_match('/^[\s\x{85}\p{Z}]|[\s\x{85}\p{Z}]$/u', $tag) === 1;
	}

	public function foldedHash(string $normalizedTag): string {
		return hash('sha256', $this->fold($normalizedTag));
	}

	public function fold(string $normalizedTag): string {
		return Normalizer::normalize(mb_convert_case($normalizedTag, MB_CASE_FOLD, 'UTF-8'), Normalizer::FORM_C) ?: $normalizedTag;
	}
}
