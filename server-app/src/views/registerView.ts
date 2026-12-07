/*!
 * SPDX-FileCopyrightText: 2026 File tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import svgTagMultiple from '@mdi/svg/svg/tag-multiple-outline.svg?raw'
import { getNavigation, View } from '@nextcloud/files'
import { t } from '@nextcloud/l10n'
import { APP_ID } from '../constants.ts'
import { getContents } from '../services/view.ts'

export const VIEW_ID = 'file-tags'

/** Registers the "File tags" navigation entry. */
export function registerFileTagsView(): void {
	getNavigation().register(new View({
		id: VIEW_ID,
		name: t(APP_ID, 'File tags'),
		caption: t(APP_ID, 'Your personal file tags and the files that have them.'),
		emptyTitle: t(APP_ID, 'No file tags yet'),
		emptyCaption: t(APP_ID, 'Tags you add to files, here or in Finder or your file manager, show up here.'),
		icon: svgTagMultiple,
		order: 26,
		getContents,
	}))
}
