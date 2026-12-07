/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { File } from '@nextcloud/files'
import { describe, expect, it, vi } from 'vitest'
import { PersonalTagsFilter } from './PersonalTagsFilter.ts'

function file(name: string, tags: string[]): File {
	return new File({
		source: `https://cloud.example/remote.php/dav/files/alice/${name}`,
		root: '/files/alice',
		owner: 'alice',
		mime: 'text/plain',
		attributes: { 'personal-tags': JSON.stringify(tags) },
	})
}

const nodes = [file('a', ['Work']), file('b', ['work']), file('c', ['Play']), file('d', [])]

describe('PersonalTagsFilter', () => {
	it('shows everything without a selection', () => {
		expect(new PersonalTagsFilter().filter(nodes)).toEqual(nodes)
	})

	it('shows files with any variant of a selected tag', () => {
		const filter = new PersonalTagsFilter()
		filter.setTags([{ name: 'Work', count: 2, variants: ['Work', 'work'] }])
		expect(filter.filter(nodes).map((node) => node.basename)).toEqual(['a', 'b'])
	})

	it('matches exactly when the entry has one variant', () => {
		const filter = new PersonalTagsFilter()
		filter.setTags([{ name: 'Work', count: 1, variants: ['Work'] }])
		expect(filter.filter(nodes).map((node) => node.basename)).toEqual(['a'])
	})

	it('combines several selected tags with OR', () => {
		const filter = new PersonalTagsFilter()
		filter.setTags([{ name: 'Work', count: 1, variants: ['Work'] }, { name: 'Play', count: 1, variants: ['Play'] }])
		expect(filter.filter(nodes).map((node) => node.basename)).toEqual(['a', 'c'])
	})

	it('announces filter and chip changes, and a chip click deselects its tag', () => {
		const filter = new PersonalTagsFilter()
		const updates = vi.fn()
		let chips: { text: string, onclick: () => void }[] = []
		filter.addEventListener('update:filter', updates)
		filter.addEventListener('update:chips', (event) => {
			chips = (event as CustomEvent).detail
		})

		filter.setTags([{ name: 'Work', count: 1, variants: ['Work'] }])
		expect(updates).toHaveBeenCalledTimes(1)
		expect(chips.map((chip) => chip.text)).toEqual(['Work'])

		chips[0].onclick()
		expect(filter.selectedTags).toEqual([])
		expect(filter.filter(nodes)).toEqual(nodes)
	})

	it('reset clears the selection and tells the panel', () => {
		const filter = new PersonalTagsFilter()
		const onReset = vi.fn()
		filter.addEventListener('reset', onReset)
		filter.setTags([{ name: 'Work', count: 1, variants: ['Work'] }])

		filter.reset()

		expect(filter.selectedTags).toEqual([])
		expect(onReset).toHaveBeenCalledOnce()
	})
})
