/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { registerFileListFilter } from '@nextcloud/files'
import { registerDavProperty } from '@nextcloud/files/dav'
import { defineCustomElement } from 'vue'
import PersonalTagsFilterPanel from './components/PersonalTagsFilterPanel.vue'
import { DAV_NAMESPACE, DAV_PROPERTY } from './constants.ts'
import { FILTER_TAG_NAME, PersonalTagsFilter } from './filters/PersonalTagsFilter.ts'
import { registerPersonalTagsSidebarTab } from './sidebar/registerSidebarTab.ts'
import { registerPersonalTagsView } from './views/registerView.ts'

registerDavProperty(DAV_PROPERTY, { pt: DAV_NAMESPACE })

window.customElements.define(FILTER_TAG_NAME, defineCustomElement(PersonalTagsFilterPanel, { shadowRoot: false }))
registerFileListFilter(new PersonalTagsFilter())

registerPersonalTagsView()
registerPersonalTagsSidebarTab()
