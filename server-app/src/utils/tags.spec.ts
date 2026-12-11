/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { File } from '@nextcloud/files'
import { describe, expect, it } from 'vitest'
import { getNodeTags, hasAnyTag, isAlreadyTagged, setNodeTags, validateTag } from './tags.ts'

function node(attributes: Record<string, unknown> = {}): File {
	return new File({ source: 'https://cloud.example/remote.php/dav/files/alice/a.txt', root: '/files/alice', owner: 'alice', mime: 'text/plain', attributes })
}

describe('getNodeTags', () => {
	it('parses the JSON property', () => {
		expect(getNodeTags(node({ 'personal-tags': '["Work","R&D/2026"]' }))).toEqual(['Work', 'R&D/2026'])
	})

	it('accepts an already parsed array and drops non-strings', () => {
		expect(getNodeTags(node({ 'personal-tags': ['a', 1, null, 'b'] }))).toEqual(['a', 'b'])
	})

	it('treats a missing, empty or malformed property as no tags', () => {
		expect(getNodeTags(node())).toEqual([])
		expect(getNodeTags(node({ 'personal-tags': '' }))).toEqual([])
		expect(getNodeTags(node({ 'personal-tags': '{not json' }))).toEqual([])
		expect(getNodeTags(node({ 'personal-tags': '{"a":1}' }))).toEqual([])
	})
})

describe('setNodeTags', () => {
	it('stores tags in the property format', () => {
		const file = node()
		setNodeTags(file, ['x', 'y'])
		expect(file.attributes['personal-tags']).toBe('["x","y"]')
		expect(getNodeTags(file)).toEqual(['x', 'y'])
	})
})

describe('hasAnyTag', () => {
	it('matches exact names only', () => {
		expect(hasAnyTag(['Work'], ['Work'])).toBe(true)
		expect(hasAnyTag(['Work'], ['work'])).toBe(false)
		expect(hasAnyTag([], ['Work'])).toBe(false)
	})
})

describe('isAlreadyTagged', () => {
	it('compares exactly when case matters', () => {
		expect(isAlreadyTagged(['Work'], 'work', false)).toBe(false)
		expect(isAlreadyTagged(['Work'], 'Work', false)).toBe(true)
	})

	it('ignores case when configured', () => {
		expect(isAlreadyTagged(['Work'], 'WORK', true)).toBe(true)
		expect(isAlreadyTagged(['Work'], 'Play', true)).toBe(false)
	})
})

describe('validateTag', () => {
	it('accepts ordinary tags, including at the byte limit', () => {
		expect(validateTag('R&D/2026; Q1')).toBeNull()
		expect(validateTag('two  spaces')).toBeNull()
		expect(validateTag('a'.repeat(255))).toBeNull()
	})

	it('rejects what the server rejects', () => {
		expect(validateTag('')).toBe('empty')
		expect(validateTag('a\nb')).toBe('line-break')
		expect(validateTag('a\rb')).toBe('line-break')
		expect(validateTag('a\0b')).toBe('line-break')
		expect(validateTag(' a')).toBe('outer-whitespace')
		expect(validateTag('a ')).toBe('outer-whitespace')
		expect(validateTag('a\t')).toBe('outer-whitespace')
		expect(validateTag('\u00A0a')).toBe('outer-whitespace')
		expect(validateTag('a\u3000')).toBe('outer-whitespace')
		expect(validateTag('a,b')).toBe('comma')
		expect(validateTag(',')).toBe('comma')
		expect(validateTag('shared:Work')).toBe('reserved-prefix')
		expect(validateTag('Hidden:Work')).toBe('reserved-prefix')
		expect(validateTag('not shared:here')).toBeNull()
		expect(validateTag('a'.repeat(256))).toBe('too-long')
		expect(validateTag('ü'.repeat(128))).toBe('too-long')
	})
})
