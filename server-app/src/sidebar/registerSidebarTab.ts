/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import svgTagOutline from '@mdi/svg/svg/tag-outline.svg?raw'
import { registerSidebarTab } from '@nextcloud/files'
import { t } from '@nextcloud/l10n'
import { isPublicShare } from '@nextcloud/sharing/public'
import { defineAsyncComponent, defineCustomElement } from 'vue'
import { APP_ID } from '../constants.ts'

const tagName = 'personal-tags-sidebar-tab'

/** Registers the "Personal tags" tab in the files sidebar. */
export function registerPersonalTagsSidebarTab(): void {
	registerSidebarTab({
		id: APP_ID,
		tagName,
		order: 70,
		displayName: t(APP_ID, 'Personal tags'),
		iconSvgInline: svgTagOutline,
		// Tags are personal, so they are not offered on public share pages.
		enabled: ({ node }) => !isPublicShare() && node.fileid !== undefined,
		async onInit() {
			const component = defineAsyncComponent(() => import('../components/PersonalTagsSidebarTab.vue'))
			window.customElements.define(tagName, defineCustomElement(component, { shadowRoot: false }))
		},
	})
}
