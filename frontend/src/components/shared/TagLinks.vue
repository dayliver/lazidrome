<script setup>
import { computed, onMounted } from 'vue'
import SafeImage from '@/components/shared/SafeImage.vue'
import { useTrackTags } from '@/composables/useTrackTags'

defineProps({
  tags: { type: Array, required: true },
})

const { allTags, fetchTags } = useTrackTags()
const tagsWithCovers = computed(() => new Set(
  allTags.value.filter((tag) => tag.hasImage).map((tag) => tag.name),
))

onMounted(() => void fetchTags())
</script>

<template>
  <div class="flex flex-wrap gap-2 px-2 mb-6">
    <RouterLink
      v-for="tag in tags"
      :key="tag"
      :to="{ name: 'tag-detail', params: { name: tag } }"
      class="inline-flex items-center gap-1.5 px-3 py-1.5 bg-muted text-muted-foreground text-[10px] font-black rounded-md uppercase tracking-wider border hover:bg-primary/10 hover:text-primary transition-colors"
    >
      <SafeImage
        v-if="tagsWithCovers.has(tag)"
        sign-type="tag"
        :sign-id="tag"
        type="tag"
        aria-hidden="true"
        class="size-5 shrink-0 rounded"
      />
      <span>#{{ tag }}</span>
    </RouterLink>
  </div>
</template>
