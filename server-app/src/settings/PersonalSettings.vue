<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->
<template>
	<NcSettingsSection
		:name="t('personal_tags', 'Personal tags')"
		:description="t('personal_tags', 'Tags are always stored with their exact case. This only changes how the web interface searches and groups them.')">
		<NcCheckboxRadioSwitch
			v-for="option of options"
			:key="option.value"
			v-model="choice"
			type="radio"
			name="personal_tags_case"
			:value="option.value"
			:disabled="saving"
			@update:model-value="save">
			{{ option.label }}
		</NcCheckboxRadioSwitch>
	</NcSettingsSection>
</template>

<script setup lang="ts">
import type { CaseChoice } from '../services/api.ts'

import { showError } from '@nextcloud/dialogs'
import { loadState } from '@nextcloud/initial-state'
import { t } from '@nextcloud/l10n'
import { ref } from 'vue'
import NcCheckboxRadioSwitch from '@nextcloud/vue/components/NcCheckboxRadioSwitch'
import NcSettingsSection from '@nextcloud/vue/components/NcSettingsSection'
import { APP_ID } from '../constants.ts'
import { saveChoice } from '../services/api.ts'

const adminDefault = loadState<boolean>(APP_ID, 'default', false)
const choice = ref<CaseChoice>(loadState<CaseChoice>(APP_ID, 'choice', 'default'))
// v-model has already changed `choice` when save() runs, so the last saved value is kept separately.
let saved = choice.value
const saving = ref(false)

const options: { value: CaseChoice, label: string }[] = [
	{
		value: 'default',
		label: adminDefault
			? t(APP_ID, 'Use the default (currently case-insensitive)')
			: t(APP_ID, 'Use the default (currently case-sensitive)'),
	},
	{ value: 'on', label: t(APP_ID, 'Ignore case when searching and grouping tags') },
	{ value: 'off', label: t(APP_ID, 'Respect case when searching and grouping tags') },
]

async function save(value: CaseChoice): Promise<void> {
	saving.value = true
	try {
		saved = (await saveChoice(value)).choice
		choice.value = saved
	} catch {
		choice.value = saved
		showError(t(APP_ID, 'Could not save the setting.'))
	} finally {
		saving.value = false
	}
}
</script>
