/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { File } from '@nextcloud/files'
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { changePersonalTags, fetchPersonalTags, fetchVisibleTags } from '../services/api.ts'
import PersonalTagsSidebarTab from './PersonalTagsSidebarTab.vue'

vi.mock('../services/api.ts', () => ({ fetchPersonalTags: vi.fn(), fetchVisibleTags: vi.fn(), changePersonalTags: vi.fn() }))
const caseInsensitive = vi.hoisted(() => ({ value: false }))
vi.mock('@nextcloud/initial-state', () => ({ loadState: () => caseInsensitive.value }))
vi.mock(import('@nextcloud/event-bus'), async (importOriginal) => ({ ...(await importOriginal()), emit: vi.fn() }))

function node(fileid = 5): File {
	return new File({ id: fileid, source: `https://cloud.example/remote.php/dav/files/alice/f${fileid}`, root: '/files/alice', owner: 'alice', mime: 'text/plain' })
}

async function mountTab(file = node()) {
	const wrapper = mount(PersonalTagsSidebarTab, { props: { node: file } })
	await flushPromises()
	return wrapper
}

async function typeAndSubmit(wrapper: Awaited<ReturnType<typeof mountTab>>, text: string) {
	await wrapper.find('input').setValue(text)
	await wrapper.find('form').trigger('submit')
	await flushPromises()
}

describe('PersonalTagsSidebarTab', () => {
	beforeEach(() => {
		caseInsensitive.value = false
		vi.mocked(fetchPersonalTags).mockReset().mockResolvedValue({ tags: ['Work'], revision: 1 })
		vi.mocked(fetchVisibleTags).mockReset().mockResolvedValue([{ name: 'Work', count: 1, variants: ['Work'] }, { name: 'Play', count: 1, variants: ['Play'] }])
		vi.mocked(changePersonalTags).mockReset()
	})

	it('shows the tags of the file and suggests the other known tags', async () => {
		const wrapper = await mountTab()
		expect(fetchPersonalTags).toHaveBeenCalledWith(5)
		expect(wrapper.findAll('.personal-tags-tab__name').map((el) => el.text())).toEqual(['Work'])
		expect(wrapper.findAll('option').map((el) => el.attributes('value'))).toEqual(['Play'])
	})

	it('adds a tag and updates the node', async () => {
		vi.mocked(changePersonalTags).mockResolvedValue({ tags: ['Play', 'Work'], revision: 2 })
		const file = node()
		const wrapper = await mountTab(file)

		await typeAndSubmit(wrapper, 'Play')

		expect(changePersonalTags).toHaveBeenCalledWith(5, ['Play'], [])
		expect(wrapper.findAll('.personal-tags-tab__name').map((el) => el.text())).toEqual(['Play', 'Work'])
		expect(file.attributes['personal-tags']).toBe('["Play","Work"]')
	})

	it('removes a tag', async () => {
		vi.mocked(changePersonalTags).mockResolvedValue({ tags: [], revision: 2 })
		const wrapper = await mountTab()

		await wrapper.find('.personal-tags-tab__tag button').trigger('click')
		await flushPromises()

		expect(changePersonalTags).toHaveBeenCalledWith(5, [], ['Work'])
		expect(wrapper.find('.personal-tags-tab__empty').exists()).toBe(true)
	})

	it('adds a tag differing only in case when case matters', async () => {
		vi.mocked(changePersonalTags).mockResolvedValue({ tags: ['Work', 'work'], revision: 2 })
		const wrapper = await mountTab()
		await typeAndSubmit(wrapper, 'work')
		expect(changePersonalTags).toHaveBeenCalledWith(5, ['work'], [])
	})

	it('treats a case variant as present with case-insensitive display', async () => {
		caseInsensitive.value = true
		const wrapper = await mountTab()
		await typeAndSubmit(wrapper, 'WORK')
		expect(changePersonalTags).not.toHaveBeenCalled()
	})

	it('explains invalid tags without a request', async () => {
		const wrapper = await mountTab()
		await typeAndSubmit(wrapper, '')
		expect(changePersonalTags).not.toHaveBeenCalled()
		expect(wrapper.find('.personal-tags-tab__error').text()).toContain('cannot be empty')
	})

	it('explains that tags cannot contain commas', async () => {
		const wrapper = await mountTab()
		await typeAndSubmit(wrapper, 'red,blue')
		expect(changePersonalTags).not.toHaveBeenCalled()
		expect(wrapper.find('.personal-tags-tab__error').text()).toContain('cannot contain commas')
	})

	it('shows an error when saving fails and keeps the tags', async () => {
		vi.mocked(changePersonalTags).mockRejectedValue(new Error('500'))
		const wrapper = await mountTab()
		await typeAndSubmit(wrapper, 'Play')
		expect(wrapper.find('.personal-tags-tab__error').exists()).toBe(true)
		expect(wrapper.findAll('.personal-tags-tab__name').map((el) => el.text())).toEqual(['Work'])
	})

	it('ignores a late answer for a file the user already left', async () => {
		let resolveFirst: (value: { tags: string[], revision: number }) => void = () => {}
		vi.mocked(fetchPersonalTags)
			.mockImplementationOnce(() => new Promise((resolve) => {
				resolveFirst = resolve
			}))
			.mockResolvedValueOnce({ tags: ['second'], revision: 1 })
		const wrapper = mount(PersonalTagsSidebarTab, { props: { node: node(1) } })
		await wrapper.setProps({ node: node(2) })
		await flushPromises()
		resolveFirst({ tags: ['first'], revision: 1 })
		await flushPromises()

		expect(wrapper.findAll('.personal-tags-tab__name').map((el) => el.text())).toEqual(['second'])
	})
})
