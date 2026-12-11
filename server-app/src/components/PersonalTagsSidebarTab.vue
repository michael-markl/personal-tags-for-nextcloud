<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->
<template>
	<div class="personal-tags-tab">
		<p v-if="error" class="personal-tags-tab__error">
			{{ error }}
		</p>
		<ul v-if="tags.length > 0" class="personal-tags-tab__list" :aria-label="t('personal_tags', 'Tags of this file')">
			<li v-for="tag of tags" :key="tag" class="personal-tags-tab__tag">
				<NcIconSvgWrapper :path="mdiTagOutline" :size="16" />
				<span class="personal-tags-tab__name">{{ tag }}</span>
				<NcButton
					variant="tertiary-no-background"
					:aria-label="t('personal_tags', 'Remove tag {tag}', { tag })"
					:disabled="busy"
					@click="remove(tag)">
					<template #icon>
						<NcIconSvgWrapper :path="mdiClose" :size="16" />
					</template>
				</NcButton>
			</li>
		</ul>
		<p v-else-if="!loading" class="personal-tags-tab__empty">
			{{ t('personal_tags', 'No tags yet') }}
		</p>
		<form class="personal-tags-tab__add" @submit.prevent="add">
			<NcTextField
				v-model="newTag"
				:label="t('personal_tags', 'Add a tag')"
				:disabled="busy || loading"
				:list="datalistId" />
			<datalist :id="datalistId">
				<option v-for="suggestion of suggestions" :key="suggestion" :value="suggestion" />
			</datalist>
		</form>
	</div>
</template>

<script setup lang="ts">
import type { INode } from '@nextcloud/files'

import { mdiClose, mdiTagOutline } from '@mdi/js'
import { emit } from '@nextcloud/event-bus'
import { loadState } from '@nextcloud/initial-state'
import { t } from '@nextcloud/l10n'
import { computed, ref, watch } from 'vue'
import NcButton from '@nextcloud/vue/components/NcButton'
import NcIconSvgWrapper from '@nextcloud/vue/components/NcIconSvgWrapper'
import NcTextField from '@nextcloud/vue/components/NcTextField'
import { APP_ID } from '../constants.ts'
import { changePersonalTags, fetchPersonalTags, fetchVisibleTags } from '../services/api.ts'
import { isAlreadyTagged, setNodeTags, validateTag } from '../utils/tags.ts'

const props = defineProps<{
	node: INode
	active?: boolean
}>()

const caseInsensitive = loadState<boolean>(APP_ID, 'case-insensitive', false)
const datalistId = `personal-tags-suggestions-${Math.random().toString(36).slice(2)}`

const tags = ref<string[]>([])
const known = ref<string[]>([])
const newTag = ref('')
const loading = ref(false)
const busy = ref(false)
const error = ref('')

const suggestions = computed(() => known.value.filter((tag) => !isAlreadyTagged(tags.value, tag, caseInsensitive)))

const messages: Record<string, string> = {
	empty: t(APP_ID, 'A tag cannot be empty.'),
	'outer-whitespace': t(APP_ID, 'A tag cannot start or end with spaces.'),
	'line-break': t(APP_ID, 'A tag cannot contain line breaks.'),
	comma: t(APP_ID, 'A tag cannot contain commas.'),
	'reserved-prefix': t(APP_ID, 'A tag cannot start with "shared/" or "hidden/", which mark system tags in file managers.'),
	'too-long': t(APP_ID, 'A tag can be at most 255 bytes long.'),
}

async function load(node: INode): Promise<void> {
	if (node.fileid === undefined) {
		return
	}
	loading.value = true
	error.value = ''
	try {
		const [personalTags, visible] = await Promise.all([fetchPersonalTags(node.fileid), fetchVisibleTags()])
		// Ignore late answers for a node the user already left.
		if (props.node.fileid === node.fileid) {
			tags.value = personalTags.tags
			known.value = visible.flatMap((tag) => tag.variants)
		}
	} catch {
		error.value = t(APP_ID, 'Could not load the tags of this file.')
	} finally {
		loading.value = false
	}
}

async function apply(addTags: string[], removeTags: string[]): Promise<void> {
	const fileid = props.node.fileid
	if (fileid === undefined) {
		return
	}
	busy.value = true
	error.value = ''
	try {
		const result = await changePersonalTags(fileid, addTags, removeTags)
		if (props.node.fileid === fileid) {
			tags.value = result.tags
			setNodeTags(props.node, result.tags)
			emit('files:node:updated', props.node)
		}
	} catch {
		error.value = t(APP_ID, 'Could not save the tags of this file.')
	} finally {
		busy.value = false
	}
}

async function add(): Promise<void> {
	const tag = newTag.value.trim()
	const problem = validateTag(tag)
	if (problem !== null) {
		error.value = messages[problem]
		return
	}
	newTag.value = ''
	if (isAlreadyTagged(tags.value, tag, caseInsensitive)) {
		return
	}
	await apply([tag], [])
}

async function remove(tag: string): Promise<void> {
	await apply([], [tag])
}

watch(() => props.node, (node) => {
	tags.value = []
	load(node)
}, { immediate: true })
</script>

<style scoped>
.personal-tags-tab {
	display: flex;
	flex-direction: column;
	gap: calc(2 * var(--default-grid-baseline));
	padding: calc(2 * var(--default-grid-baseline));
}

.personal-tags-tab__list {
	display: flex;
	flex-direction: column;
	gap: var(--default-grid-baseline);
}

.personal-tags-tab__tag {
	display: flex;
	align-items: center;
	gap: var(--default-grid-baseline);
}

.personal-tags-tab__name {
	flex: 1;
	overflow-wrap: anywhere;
}

.personal-tags-tab__error {
	color: var(--color-text-error, var(--color-error));
}
</style>
