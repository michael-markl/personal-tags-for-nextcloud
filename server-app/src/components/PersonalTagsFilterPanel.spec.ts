/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { PersonalTagsFilter } from '../filters/PersonalTagsFilter.ts'
import { fetchVisibleTags } from '../services/api.ts'
import PersonalTagsFilterPanel from './PersonalTagsFilterPanel.vue'

vi.mock('../services/api.ts', () => ({ fetchVisibleTags: vi.fn() }))

const work = { name: 'Work', count: 2, variants: ['Work', 'work'] }
const play = { name: 'Play', count: 1, variants: ['Play'] }

describe('PersonalTagsFilterPanel', () => {
	beforeEach(() => {
		vi.mocked(fetchVisibleTags).mockResolvedValue([work, play])
	})

	it('lists the visible tags and applies the selection to the filter', async () => {
		const filter = new PersonalTagsFilter()
		const wrapper = mount(PersonalTagsFilterPanel, { props: { filter } })
		await flushPromises()

		const buttons = wrapper.findAll('button')
		expect(buttons.map((button) => button.text())).toEqual(['Work', 'Play'])

		await buttons[0].trigger('click')
		expect(filter.selectedTags).toEqual([work])
	})

	it('clears its selection when the filter is reset', async () => {
		const filter = new PersonalTagsFilter()
		filter.setTags([work])
		const wrapper = mount(PersonalTagsFilterPanel, { props: { filter } })
		await flushPromises()

		filter.reset()
		await flushPromises()

		expect(wrapper.findAll('button[aria-pressed="true"]')).toHaveLength(0)
	})

	it('says so when there are no tags', async () => {
		vi.mocked(fetchVisibleTags).mockResolvedValue([])
		const wrapper = mount(PersonalTagsFilterPanel, { props: { filter: new PersonalTagsFilter() } })
		await flushPromises()
		expect(wrapper.text()).toContain('No personal tags yet')
	})
})
