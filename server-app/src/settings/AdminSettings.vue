<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->
<template>
	<NcSettingsSection
		:name="t('personal_tags', 'Personal tags')"
		:description="t('personal_tags', 'Tags are always stored with their exact case. This only changes how the web interface searches and groups them, for users who follow the default.')">
		<NcCheckboxRadioSwitch
			v-model="caseInsensitive"
			type="switch"
			:disabled="saving"
			@update:model-value="save">
			{{ t('personal_tags', 'Case-insensitive tag search and display by default') }}
		</NcCheckboxRadioSwitch>
	</NcSettingsSection>
</template>

<script setup lang="ts">
import { showError } from '@nextcloud/dialogs'
import { loadState } from '@nextcloud/initial-state'
import { t } from '@nextcloud/l10n'
import { ref } from 'vue'
import NcCheckboxRadioSwitch from '@nextcloud/vue/components/NcCheckboxRadioSwitch'
import NcSettingsSection from '@nextcloud/vue/components/NcSettingsSection'
import { APP_ID } from '../constants.ts'
import { saveDefault } from '../services/api.ts'

const caseInsensitive = ref(loadState<boolean>(APP_ID, 'default', false))
const saving = ref(false)

async function save(value: boolean): Promise<void> {
	saving.value = true
	try {
		caseInsensitive.value = await saveDefault(value)
	} catch {
		caseInsensitive.value = !value
		showError(t(APP_ID, 'Could not save the setting.'))
	} finally {
		saving.value = false
	}
}
</script>
