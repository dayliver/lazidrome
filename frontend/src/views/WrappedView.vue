<script setup>
import { ref, computed, watch, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import { Play } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { usePreferencesStore } from '@/stores/preferences'
import { useRequiresAuth } from '@/composables/useRequiresAuth'
import PageLayout from '@/components/layout/PageLayout.vue'
import ViewHeader from '@/components/shared/ViewHeader.vue'
import AuthEmptyState from '@/components/shared/AuthEmptyState.vue'
import LoadingSpinner from '@/components/shared/LoadingSpinner.vue'
import DeviceScopeSelect from '@/components/shared/DeviceScopeSelect.vue'
import SafeImage from '@/components/shared/SafeImage.vue'
import ChartTotalsStrip from '@/components/charts/ChartTotalsStrip.vue'
import ChartDualPanel from '@/components/charts/ChartDualPanel.vue'
import ChartPodium from '@/components/charts/ChartPodium.vue'
import ChartRankRow from '@/components/charts/ChartRankRow.vue'
import ChartArtistPodium from '@/components/charts/ChartArtistPodium.vue'
import ChartArtistRankRow from '@/components/charts/ChartArtistRankRow.vue'
import HabitBarChart from '@/components/charts/HabitBarChart.vue'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  formatListenSeconds,
  orderDayOfWeekMonFirst,
  labelTimeHabitBuckets,
} from '@/lib/listenTime'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const library = useLibraryStore()
const player = usePlayerStore()
const prefs = usePreferencesStore()
const { showAuthEmpty } = useRequiresAuth()

const data = ref(null)
const loading = ref(true)
const error = ref(null)

const routeYear = computed(() => {
  const y = Number(route.params.year)
  return Number.isInteger(y) ? y : null
})

const yearModel = computed({
  get: () => String(data.value?.year ?? routeYear.value ?? ''),
  set: (v) => router.replace({ name: 'wrapped', params: { year: v } }),
})

const yearOptions = computed(() => {
  const years = new Set(data.value?.availableYears ?? [])
  if (data.value?.year) years.add(data.value.year)
  return [...years].sort((a, b) => b - a)
})

const load = async () => {
  if (showAuthEmpty.value) {
    data.value = null
    loading.value = false
    return
  }
  loading.value = true
  error.value = null
  try {
    data.value = await library.fetchStatsWrapped(
      routeYear.value,
      prefs.effectiveTimezone,
      prefs.statsDeviceScope,
    )
  } catch (e) {
    console.error(e)
    error.value = e
    data.value = null
  } finally {
    loading.value = false
  }
}

onMounted(load)
watch(
  [routeYear, showAuthEmpty, () => prefs.effectiveTimezone, () => prefs.statsDeviceScope],
  () => void load(),
)

const tracks = computed(() => data.value?.tracks ?? [])
const artists = computed(() => data.value?.artists ?? [])
const restTracks = computed(() => tracks.value.slice(3))
const restArtists = computed(() => artists.value.slice(3))
const hasPlays = computed(() => (data.value?.totals?.totalPlays ?? 0) > 0)

const totalHours = computed(() => Math.round((data.value?.totals?.totalListenSec ?? 0) / 3600))

/** 'yyyy-MM-dd' → 지역화된 "3월 14일". 날짜만 다루므로 UTC 정오로 고정해 하루 밀림을 막는다. */
function formatDay(isoDate) {
  if (!isoDate) return ''
  const [y, m, d] = isoDate.split('-').map(Number)
  return new Intl.DateTimeFormat(locale.value, {
    month: 'long',
    day: 'numeric',
    timeZone: 'UTC',
  }).format(new Date(Date.UTC(y, m - 1, d, 12)))
}
function formatFirstPlayDate(iso) {
  if (!iso) return ''
  return formatDay(iso.slice(0, 10))
}

const monthlyChart = computed(() =>
  (data.value?.monthly ?? []).map((m) => ({
    key: `m${m.month}`,
    label: t('wrapped.monthShort', { m: m.month }),
    listenSec: m.listenSec,
  })),
)
const dayChart = computed(() => orderDayOfWeekMonFirst(data.value?.dayOfWeek))
const timeChart = computed(() => labelTimeHabitBuckets(data.value?.timeOfDay))

const topMonth = computed(() => {
  const rows = data.value?.monthly ?? []
  let best = null
  for (const m of rows) if (m.listenSec > 0 && (!best || m.listenSec > best.listenSec)) best = m
  return best
})

const highlights = computed(() => {
  const d = data.value
  if (!d) return []
  const items = [
    {
      key: 'activeDays',
      label: t('wrapped.highlights.activeDays'),
      value: t('wrapped.days', { n: d.activeDays }),
    },
  ]
  if (d.longestStreak) {
    items.push({
      key: 'streak',
      label: t('wrapped.highlights.streak'),
      value: t('wrapped.days', { n: d.longestStreak.days }),
      detail: `${formatDay(d.longestStreak.from)} – ${formatDay(d.longestStreak.to)}`,
    })
  }
  if (d.peakDay) {
    items.push({
      key: 'peakDay',
      label: t('wrapped.highlights.peakDay'),
      value: formatDay(d.peakDay.date),
      detail: formatListenSeconds(d.peakDay.listenSec),
    })
  }
  if (topMonth.value) {
    items.push({
      key: 'topMonth',
      label: t('wrapped.highlights.topMonth'),
      value: t('wrapped.monthLong', { m: topMonth.value.month }),
      detail: formatListenSeconds(topMonth.value.listenSec),
    })
  }
  if (d.peakHour) {
    items.push({
      key: 'peakHour',
      label: t('wrapped.highlights.peakHour'),
      value: t('wrapped.hourRange', { from: d.peakHour.hour, to: (d.peakHour.hour + 1) % 24 }),
      detail: formatListenSeconds(d.peakHour.listenSec),
    })
  }
  return items
})

const devices = computed(() => {
  const rows = data.value?.devices ?? []
  const total = rows.reduce((a, r) => a + (r.listenSec || 0), 0) || 1
  return rows.map((r) => ({
    ...r,
    label: r.name || t('wrapped.unknownDevice'),
    pct: Math.round(((r.listenSec || 0) / total) * 100),
  }))
})

function playTrackAt(index) {
  if (!tracks.value.length) return
  void player.playList(tracks.value, index)
}

function playFirstTrack() {
  const track = data.value?.firstPlay?.track
  if (track) void player.playList([track], 0)
}
</script>

<template>
  <PageLayout spacing="8">
    <div class="space-y-2 border-b pb-4">
      <Button as-child variant="ghost" size="sm" class="-ml-2 w-fit">
        <RouterLink to="/charts">{{ t('charts.backToList') }}</RouterLink>
      </Button>
      <ViewHeader
        :title="data?.year ? t('wrapped.titleYear', { year: data.year }) : t('wrapped.title')"
        :description="t('wrapped.description')"
        :show-action="false"
      />
    </div>

    <AuthEmptyState v-if="showAuthEmpty" :description="t('charts.authEmpty')" />

    <template v-else>
      <div class="flex flex-col gap-3 sm:flex-row sm:flex-wrap sm:items-center">
        <Select v-if="yearOptions.length" v-model="yearModel">
          <SelectTrigger class="w-full sm:w-[140px]" :aria-label="t('wrapped.year')">
            <SelectValue :placeholder="t('wrapped.year')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="y in yearOptions" :key="y" :value="String(y)">
              {{ t('wrapped.yearOption', { year: y }) }}
            </SelectItem>
          </SelectContent>
        </Select>
        <DeviceScopeSelect />
      </div>

      <LoadingSpinner v-if="loading && !data" size="lg" :label="t('charts.loading')" />

      <div
        v-else-if="error"
        class="rounded-xl border border-destructive/30 bg-destructive/5 px-4 py-3 text-sm text-destructive"
      >
        {{ t('wrapped.loadError') }}
      </div>

      <p v-else-if="!hasPlays" class="text-sm text-muted-foreground py-8 text-center">
        {{ t('wrapped.empty', { year: data?.year ?? '' }) }}
      </p>

      <template v-else-if="data">
        <!-- 요약 -->
        <section class="space-y-4">
          <div class="rounded-2xl border bg-gradient-to-br from-primary/15 via-card to-card p-6 sm:p-8">
            <p class="text-sm font-semibold text-muted-foreground">
              {{ t('wrapped.heroLead', { year: data.year }) }}
            </p>
            <p class="mt-2 text-4xl sm:text-6xl font-black tabular-nums leading-none">
              {{ t('wrapped.heroHours', { h: totalHours.toLocaleString() }) }}
            </p>
            <p v-if="data.isPartialYear" class="mt-3 text-xs text-muted-foreground">
              {{ t('wrapped.partialYear') }}
            </p>
          </div>
          <ChartTotalsStrip :totals="data.totals" />
        </section>

        <!-- 하이라이트 -->
        <section class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.highlights') }}</h2>
          <div class="grid grid-cols-2 lg:grid-cols-3 gap-3">
            <div
              v-for="item in highlights"
              :key="item.key"
              class="rounded-xl border bg-card/60 p-4"
            >
              <p class="text-xs font-semibold text-muted-foreground">{{ item.label }}</p>
              <p class="mt-1 text-xl sm:text-2xl font-black tabular-nums">{{ item.value }}</p>
              <p v-if="item.detail" class="mt-0.5 text-xs text-muted-foreground">{{ item.detail }}</p>
            </div>

            <button
              v-if="data.firstPlay?.track"
              type="button"
              class="col-span-2 lg:col-span-1 rounded-xl border bg-card/60 p-4 text-left transition-colors hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('wrapped.playFirst', { title: data.firstPlay.track.title })"
              @click="playFirstTrack"
            >
              <p class="text-xs font-semibold text-muted-foreground">
                {{ t('wrapped.highlights.firstPlay') }}
              </p>
              <p class="mt-1 text-base font-bold truncate">{{ data.firstPlay.track.title }}</p>
              <p class="text-xs text-muted-foreground truncate">
                {{ data.firstPlay.track.artist || t('common.unknownArtist') }} ·
                {{ formatFirstPlayDate(data.firstPlay.playedAt) }}
              </p>
            </button>
          </div>
        </section>

        <!-- 월별 -->
        <section class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.monthly') }}</h2>
          <div class="rounded-xl border bg-card/40 p-4">
            <HabitBarChart :data="monthlyChart" variant="time" />
          </div>
        </section>

        <!-- 곡·아티스트 순위 -->
        <section class="space-y-3">
          <div class="flex items-center justify-between gap-3">
            <h2 class="text-lg font-bold">{{ t('wrapped.sections.top') }}</h2>
            <Button v-if="tracks.length" size="sm" variant="secondary" @click="playTrackAt(0)">
              <Play class="w-4 h-4 mr-1.5 fill-current" />
              {{ t('wrapped.playTop', { n: tracks.length }) }}
            </Button>
          </div>
          <ChartDualPanel>
            <template #tracks>
              <ChartPodium :tracks="tracks" @play="playTrackAt" />
              <ul v-if="restTracks.length" class="flex flex-col gap-2">
                <li v-for="(track, idx) in restTracks" :key="track.id">
                  <ChartRankRow :rank="idx + 4" :track="track" @play="playTrackAt(idx + 3)" />
                </li>
              </ul>
            </template>
            <template #artists>
              <ChartArtistPodium :artists="artists" />
              <ul v-if="restArtists.length" class="flex flex-col gap-2">
                <li v-for="(artist, idx) in restArtists" :key="artist.id">
                  <ChartArtistRankRow :rank="idx + 4" :artist="artist" />
                </li>
              </ul>
            </template>
          </ChartDualPanel>
        </section>

        <!-- 앨범 -->
        <section v-if="data.albums?.length" class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.albums') }}</h2>
          <ul class="grid grid-cols-3 sm:grid-cols-6 gap-3">
            <li v-for="(album, idx) in data.albums" :key="album.id" class="min-w-0">
              <RouterLink
                :to="{ name: 'album-detail', params: { id: album.id } }"
                class="group block focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring rounded-lg"
              >
                <div class="relative aspect-square rounded-lg overflow-hidden bg-muted ring-1 ring-border">
                  <SafeImage
                    v-if="album.albumCoverType"
                    sign-type="album"
                    :sign-id="album.id"
                    type="album"
                    :alt="t('common.albumCoverAlt', { name: album.name })"
                    class="absolute inset-0 w-full h-full"
                  />
                  <span
                    class="absolute left-1.5 top-1.5 rounded-md bg-background/85 px-1.5 text-xs font-black tabular-nums"
                  >{{ idx + 1 }}</span>
                </div>
                <p class="mt-1.5 text-sm font-semibold truncate group-hover:text-primary" :title="album.name">
                  {{ album.name }}
                </p>
                <p class="text-xs text-muted-foreground">{{ formatListenSeconds(album.period_listen_sec) }}</p>
              </RouterLink>
            </li>
          </ul>
        </section>

        <!-- 태그 -->
        <section v-if="data.tags?.length" class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.tags') }}</h2>
          <ul class="flex flex-wrap gap-2">
            <li v-for="tag in data.tags" :key="tag.name">
              <RouterLink
                :to="{ name: 'tag-detail', params: { name: tag.name } }"
                class="inline-flex items-baseline gap-2 rounded-full border bg-card/60 px-3 py-1.5 text-sm hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span class="font-semibold">{{ tag.name }}</span>
                <span class="text-xs text-muted-foreground tabular-nums">
                  {{ formatListenSeconds(tag.listenSec) }}
                </span>
              </RouterLink>
            </li>
          </ul>
        </section>

        <!-- 습관 -->
        <section class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.habits') }}</h2>
          <div class="grid gap-4 lg:grid-cols-2">
            <div class="rounded-xl border bg-card/40 p-4 space-y-2">
              <p class="text-sm font-semibold text-muted-foreground">{{ t('wrapped.byDay') }}</p>
              <HabitBarChart :data="dayChart" variant="day" />
            </div>
            <div class="rounded-xl border bg-card/40 p-4 space-y-2">
              <p class="text-sm font-semibold text-muted-foreground">{{ t('wrapped.byTime') }}</p>
              <HabitBarChart :data="timeChart" variant="time" />
            </div>
          </div>
        </section>

        <!-- 기기 -->
        <section v-if="devices.length > 1" class="space-y-3">
          <h2 class="text-lg font-bold">{{ t('wrapped.sections.devices') }}</h2>
          <ul class="space-y-2">
            <li v-for="device in devices" :key="device.id ?? 'unknown'" class="space-y-1">
              <div class="flex items-baseline justify-between gap-3 text-sm">
                <span class="font-semibold truncate">{{ device.label }}</span>
                <span class="text-xs text-muted-foreground tabular-nums shrink-0">
                  {{ formatListenSeconds(device.listenSec) }} · {{ device.pct }}%
                </span>
              </div>
              <div class="h-2 rounded-full bg-muted overflow-hidden">
                <div class="h-full rounded-full bg-primary" :style="{ width: `${Math.max(device.pct, 1)}%` }" />
              </div>
            </li>
          </ul>
        </section>

        <p class="text-xs text-muted-foreground">
          {{ t('wrapped.footnote', { zone: data.timezone }) }}
        </p>
      </template>
    </template>
  </PageLayout>
</template>
