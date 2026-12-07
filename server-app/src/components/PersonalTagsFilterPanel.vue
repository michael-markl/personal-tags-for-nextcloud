<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->
<template>
	<div class="personal-tags-filter">
		<NcTextField
			v-if="available.length > 5"
			v-model="query"
			type="search"
			:label="t('personal_tags', 'Search personal tags')" />
		<NcButton
			v-for="tag of shown"
			:key="tag.name"
			alignment="start"
			:pressed="isSelected(tag)"
			variant="tertiary"
			wide
			@update:pressed="toggle(tag, $event)">
			<template #icon>
				<NcIconSvgWrapper :path="mdiTagOutline" />
			</template>
			{{ tag.name }}
		</NcButton>
		<span v-if="!loading && shown.length === 0">
			{{ t('personal_tags', 'No personal tags yet') }}
		</span>
	</div>
</template>

<script setup lang="ts">
import type { PersonalTagsFilter } from '../filters/PersonalTagsFilter.ts'
import type { VisibleTag } from '../services/api.ts'

import { mdiTagOutline } from '@mdi/js'
import { t } from '@nextcloud/l10n'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import NcButton from '@nextcloud/vue/components/NcButton'
import NcIconSvgWrapper from '@nextcloud/vue/components/NcIconSvgWrapper'
import NcTextField from '@nextcloud/vue/components/NcTextField'
import { fetchVisibleTags } from '../services/api.ts'

const props = defineProps<{
	filter: PersonalTagsFilter
}>()

const loading = ref(true)
const query = ref('')
const available = ref<VisibleTag[]>([])
const selected = ref<string[]>(props.filter.selectedTags.map((tag) => tag.name))

const shown = computed(() => {
	const needle = query.value.toLocaleLowerCase()
	return needle === '' ? available.value : available.value.filter((tag) => tag.name.toLocaleLowerCase().includes(needle))
})

function isSelected(tag: VisibleTag): boolean {
	return selected.value.includes(tag.name)
}

function toggle(tag: VisibleTag, pressed: boolean): void {
	selected.value = pressed
		? [...selected.value, tag.name]
		: selected.value.filter((name) => name !== tag.name)
	props.filter.setTags(available.value.filter((other) => selected.value.includes(other.name)))
}

function onReset(): void {
	selected.value = []
	query.value = ''
}

function onDeselect(event: Event): void {
	selected.value = selected.value.filter((name) => name !== (event as CustomEvent<string>).detail)
}

onMounted(async () => {
	props.filter.addEventListener('reset', onReset)
	props.filter.addEventListener('deselect', onDeselect)
	try {
		available.value = await fetchVisibleTags()
	} finally {
		loading.value = false
	}
})

onUnmounted(() => {
	props.filter.removeEventListener('reset', onReset)
	props.filter.removeEventListener('deselect', onDeselect)
})
</script>

<style scoped>
.personal-tags-filter {
	display: flex;
	flex-direction: column;
	gap: var(--default-grid-baseline);
}
</style>
