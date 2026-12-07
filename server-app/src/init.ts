/*!
 * SPDX-FileCopyrightText: 2026 File tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { registerFileListFilter } from '@nextcloud/files'
import { registerDavProperty } from '@nextcloud/files/dav'
import { defineCustomElement } from 'vue'
import FileTagsFilterPanel from './components/FileTagsFilterPanel.vue'
import { DAV_NAMESPACE, DAV_PROPERTY } from './constants.ts'
import { FILTER_TAG_NAME, FileTagsFilter } from './filters/FileTagsFilter.ts'
import { registerFileTagsSidebarTab } from './sidebar/registerSidebarTab.ts'
import { registerFileTagsView } from './views/registerView.ts'

registerDavProperty(DAV_PROPERTY, { ft: DAV_NAMESPACE })

window.customElements.define(FILTER_TAG_NAME, defineCustomElement(FileTagsFilterPanel, { shadowRoot: false }))
registerFileListFilter(new FileTagsFilter())

registerFileTagsView()
registerFileTagsSidebarTab()
