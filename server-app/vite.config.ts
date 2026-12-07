/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { createAppConfig } from '@nextcloud/vite-config'
import { join } from 'node:path'

export default createAppConfig({
	init: join(import.meta.dirname, 'src/init.ts'),
	admin: join(import.meta.dirname, 'src/settings/admin.ts'),
	personal: join(import.meta.dirname, 'src/settings/personal.ts'),
}, {
	createEmptyCSSEntryPoints: true,
	emptyOutputDirectory: {
		additionalDirectories: ['css'],
	},
})
