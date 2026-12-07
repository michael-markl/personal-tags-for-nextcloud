/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import svgTagMultiple from '@mdi/svg/svg/tag-multiple-outline.svg?raw'
import { getNavigation, View } from '@nextcloud/files'
import { t } from '@nextcloud/l10n'
import { APP_ID } from '../constants.ts'
import { getContents } from '../services/view.ts'

export const VIEW_ID = 'personal-tags'

/** Registers the "Personal tags" navigation entry. */
export function registerPersonalTagsView(): void {
	getNavigation().register(new View({
		id: VIEW_ID,
		name: t(APP_ID, 'Personal tags'),
		caption: t(APP_ID, 'Your personal tags and the files that have them.'),
		emptyTitle: t(APP_ID, 'No personal tags yet'),
		emptyCaption: t(APP_ID, 'Tags you add to files, here or in Finder or your file manager, show up here.'),
		icon: svgTagMultiple,
		order: 26,
		getContents,
	}))
}
