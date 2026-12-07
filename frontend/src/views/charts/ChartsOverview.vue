<script setup>
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import { Sparkles } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import ViewHeader from '@/components/shared/ViewHeader.vue'
import PageLayout from '@/components/layout/PageLayout.vue'
import AuthEmptyState from '@/components/shared/AuthEmptyState.vue'
import ChartRankPreview from '@/components/charts/ChartRankPreview.vue'
import { useRequiresAuth } from '@/composables/useRequiresAuth'

const { t } = useI18n()
const { showAuthEmpty } = useRequiresAuth()
const player = usePlayerStore()
/** 브라우저 기준 올해. 서버는 사용자 타임존으로 다시 자른다. */
const wrappedYear = new Date().getFullYear()

const sections = computed(() => [
  {
    key: 'weekly',
    shortTitle: t('charts.weekly.short'),
    description: t('charts.weekly.description'),
    range: '7d',
    detailTo: '/charts/weekly',
  },
  {
    key: 'monthly',
    shortTitle: t('charts.monthly.short'),
    description: t('charts.monthly.description'),
    range: '30d',
    detailTo: '/charts/monthly',
  },
  {
    key: 'alltime',
    shortTitle: t('charts.alltime.short'),
    description: t('charts.alltime.description'),
    range: 'all',
    detailTo: '/charts/alltime',
  },
])

function onPlay({ tracks, index }) {
  if (!tracks?.length) return
  void player.playList(tracks, index)
}
</script>

<template>
  <PageLayout spacing="8">
    <ViewHeader
      :title="t('charts.title')"
      :description="t('charts.description')"
      :show-action="false"
    />

    <AuthEmptyState v-if="showAuthEmpty" :description="t('charts.authEmpty')" />

    <template v-else>
      <RouterLink
        :to="{ name: 'wrapped', params: { year: wrappedYear } }"
        class="group flex items-center gap-4 rounded-2xl border bg-gradient-to-br from-primary/15 via-card to-card p-4 sm:p-5 transition-colors hover:border-primary/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground">
          <Sparkles class="h-5 w-5" />
        </span>
        <span class="min-w-0">
          <span class="block font-bold group-hover:text-primary">
            {{ t('wrapped.cta.title', { year: wrappedYear }) }}
          </span>
          <span class="block text-sm text-muted-foreground">{{ t('wrapped.cta.description') }}</span>
        </span>
      </RouterLink>

      <ChartRankPreview
        v-for="section in sections"
        :key="section.key"
        :title="section.shortTitle"
        :description="section.description"
        :range="section.range"
        :detail-to="section.detailTo"
        :limit="5"
        @play-track="onPlay"
      />
    </template>
  </PageLayout>
</template>
