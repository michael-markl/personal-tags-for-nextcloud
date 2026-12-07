/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import type { IFileListFilterChip, IFileListFilterWithUi, INode } from '@nextcloud/files'
import type { VisibleTag } from '../services/api.ts'

import svgTagOutline from '@mdi/svg/svg/tag-outline.svg?raw'
import { FileListFilter } from '@nextcloud/files'
import { t } from '@nextcloud/l10n'
import { APP_ID } from '../constants.ts'
import { getNodeTags, hasAnyTag } from '../utils/tags.ts'

export const FILTER_TAG_NAME = 'personal-tags-file-list-filter'

/**
 * Shows only files that have at least one of the selected tags.
 *
 * A selected tag matches all its variants, so with case-insensitive display selecting "Work" also
 * shows files tagged "work". The variants come from the server, which folds case for this setting.
 */
export class PersonalTagsFilter extends FileListFilter implements IFileListFilterWithUi {
	#selected: VisibleTag[] = []

	public readonly displayName = t(APP_ID, 'Personal tags')
	public readonly iconSvgInline = svgTagOutline
	public readonly tagName = FILTER_TAG_NAME

	constructor() {
		super('personal_tags:tags', 80)
	}

	public get selectedTags(): VisibleTag[] {
		return this.#selected
	}

	public filter(nodes: INode[]): INode[] {
		if (this.#selected.length === 0) {
			return nodes
		}
		const names = this.#selected.flatMap((tag) => tag.variants)
		return nodes.filter((node) => hasAnyTag(getNodeTags(node), names))
	}

	public reset(): void {
		this.setTags([])
		this.dispatchEvent(new CustomEvent('reset'))
	}

	public setTags(tags: VisibleTag[]): void {
		this.#selected = [...tags]
		this.filterUpdated()
		const chips: IFileListFilterChip[] = this.#selected.map((tag) => ({
			icon: svgTagOutline,
			text: tag.name,
			onclick: () => {
				this.setTags(this.#selected.filter((other) => other.name !== tag.name))
				this.dispatchEvent(new CustomEvent('deselect', { detail: tag.name }))
			},
		}))
		this.updateChips(chips)
	}
}
