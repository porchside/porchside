package io.github.porchside.films

import android.content.Context
import android.media.MediaCodecList
import androidx.annotation.OptIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import io.github.porchside.base.Connection
import io.github.porchside.base.Home
import io.github.porchside.base.quietly
import io.github.porchside.core.Choice
import io.github.porchside.core.Film
import io.github.porchside.core.Said
import io.github.porchside.core.Server
import io.github.porchside.core.Texts
import io.github.porchside.core.Way
import io.github.porchside.core.androidWay
import io.github.porchside.core.languagesIn
import io.github.porchside.core.nextWay
import io.github.porchside.core.soundChoices
import io.github.porchside.core.textChoices
import io.github.porchside.core.usualText
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Makes a player that signs in for what it plays. */
@OptIn(UnstableApi::class)
fun newPlayer(context: Context): ExoPlayer = ExoPlayer.Builder(context)
    .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true)
    .setHandleAudioBecomingNoisy(true)
    .build()

@OptIn(UnstableApi::class)
fun ExoPlayer.load(address: String, server: Server, at: Long = 0, isConverted: Boolean = false) {
    val source = OkHttpDataSource.Factory(Connection.client).setDefaultRequestProperties(server.headers().associate { it.name to it.value })
    val factory = ProgressiveMediaSource.Factory(source)
    // By itself, it would begin again at the start of what is converted.
    if (isConverted) factory.setLoadErrorHandlingPolicy(NoSecondTry)
    setMediaSource(factory.createMediaSource(MediaItem.fromUri(address)), at)
    prepare()
}

@OptIn(UnstableApi::class)
private object NoSecondTry : DefaultLoadErrorHandlingPolicy() {
    override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo) = C.TIME_UNSET
}

/** A film while someone watches it. */
class Playing(context: Context, private val home: Home, private val settings: android.content.SharedPreferences) {
    var film by mutableStateOf<Film?>(null)
        private set
    var time by mutableDoubleStateOf(0.0)
        private set
    var length by mutableDoubleStateOf(0.0)
        private set
    var isPaused by mutableStateOf(false)
        private set
    var isWaiting by mutableStateOf(true)
        private set
    var problem by mutableStateOf("")
        private set
    var said by mutableStateOf<List<Said>>(emptyList())
        private set

    /** Which sound, and which subtitles. Zero is none. */
    var track by mutableLongStateOf(0)
        private set
    var text by mutableLongStateOf(0)
        private set
    var isTextMissing by mutableStateOf(false)
        private set
    var shift by mutableDoubleStateOf(0.0)
        private set
    var isOver by mutableStateOf(false)
        private set

    val player = newPlayer(context)
    private val server = home.server
    private val scope: CoroutineScope = MainScope()
    private var way = Way.DIRECT

    /** Where the video that is played now begins in the film. */
    private var begin = 0.0
    private var texts: Texts? = null
    private var starting: Job? = null
    private var asked = 0L
    private var hasPlayed = false
    private var failedAt = -1.0

    init {
        player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                isWaiting = playbackState == Player.STATE_BUFFERING
                if (playbackState == Player.STATE_READY && way == Way.DIRECT && player.duration > 0) length = player.duration / 1000.0
                if (playbackState == Player.STATE_ENDED) end()
            }

            // Such as when a call comes in, or headphones are pulled out.
            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                if (problem.isEmpty() && reason != Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST) isPaused = !playWhenReady
            }

            override fun onTracksChanged(tracks: Tracks) = chooseSound(tracks)

            override fun onPlayerError(error: PlaybackException) = fail()
        })
        scope.launch {
            var round = 0
            while (true) {
                delay(100)
                tick()
                if (++round % 100 == 0 && !isPaused) save()
            }
        }
    }

    // Opening

    fun open(id: Long) {
        asked = id
        film = null
        problem = ""
        isPaused = false
        isWaiting = true
        isOver = false
        player.stop()
        scope.launch {
            trying {
                val found = server.film(id)
                film = found
                length = found.length
                track = 0
                shift = 0.0
                val own = Locale.getDefault().language
                show(if (settings.getString("subtitles", "") == "off") 0 else usualText(found.files, found.info, listOf(own)))
                way = found.info?.let { androidWay(it, 0u, decoders) } ?: Way.DIRECT
                start(found.start)
            }
        }
    }

    private suspend fun trying(work: suspend () -> Unit) = try {
        work()
    } catch (error: Exception) {
        if (error is CancellationException) throw error
        stop(home.wordsFor(error))
    }

    private fun start(at: Double) {
        val film = film ?: return
        starting?.cancel()
        player.stop()
        isWaiting = true
        hasPlayed = false
        problem = ""
        time = if (at > 0.5) at else 0.0
        starting = scope.launch {
            trying {
                if (way == Way.DIRECT) {
                    begin = 0.0
                    player.load(server.filmAddress(film.item.id), server, (time * 1000).toLong())
                } else {
                    val start = if (way == Way.COPY) server.startPoint(film.item.id, time) else time
                    begin = start
                    player.load(server.convertedAddress(film.item.id, start, way == Way.CONVERT, track.toUInt()), server, isConverted = true)
                }
                // Someone may have paused it, or left the app.
                player.playWhenReady = !isPaused
            }
        }
    }

    /** In a file that is played as it is, the player can find every sound. */
    private fun chooseSound(tracks: Tracks) {
        if (way != Way.DIRECT || tracks.isEmpty) return
        val sounds = tracks.groups.filter { it.type == C.TRACK_TYPE_AUDIO }
        if (sounds.size < 2 && track == 0L) return
        if (sounds.size != film?.info?.audio?.size) {
            // It doesn't know all of them, so the server has to pick the right one.
            if (track != 0L) {
                way = Way.COPY
                start(time)
            }
            return
        }
        val chosen = sounds[track.toInt()]
        if (chosen.isSelected) return
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .setOverrideForType(TrackSelectionOverride(chosen.mediaTrackGroup, 0)).build()
    }

    /** Some files claim to be playable and then aren't. */
    private fun fail() {
        val next = nextWay(way)
        if (way != Way.DIRECT && hasPlayed && abs(time - failedAt) > 1) {
            // It worked until now, so the connection was lost, or it was paused for so long that the server gave up.
            failedAt = time
            start(time)
        } else if (film?.info?.video != null && next != null) {
            way = next
            start(time)
        } else {
            stop("This video can't be played here. The device may have gone to sleep, or the file may be damaged.")
        }
    }

    private fun stop(reason: String) {
        problem = reason
        isWaiting = false
        isPaused = true
        player.pause()
    }

    // While it plays

    private fun tick() {
        if (player.playbackState != Player.STATE_READY) return
        hasPlayed = true
        time = begin + player.currentPosition / 1000.0
        val texts = texts
        if (texts == null) {
            if (said.isNotEmpty()) said = emptyList()
            return
        }
        val now = texts.at(time)
        if (now != said) said = now
        scope.launch {
            val isThere = texts.follow(time)
            if (texts === this@Playing.texts) isTextMissing = !isThere
        }
    }

    private fun end() {
        val film = film ?: return
        // A converted video also ends when converting stops early.
        if (way != Way.DIRECT && length - time > 15) return fail()
        time = length
        isPaused = true
        val next = film.next
        scope.launch {
            save()
            if (next != null && next.online) open(next.id) else isOver = true
        }
    }

    private suspend fun save() {
        val film = film ?: return
        if (length > 0 && time >= 5) quietly { server.saveProgress(film.item.id, time, length) }
    }

    // What someone does

    fun toggle() {
        if (problem.isNotEmpty()) return
        isPaused = !isPaused
        player.playWhenReady = !isPaused
        if (isPaused) scope.launch { save() }
    }

    fun pause() {
        if (!isPaused) toggle()
    }

    fun skip(seconds: Double) = seek(time + seconds)

    fun seek(to: Double) {
        val goal = to.coerceIn(0.0, maxOf(0.0, length - 1))
        if (way == Way.DIRECT && player.playbackState != Player.STATE_IDLE) {
            time = goal
            player.seekTo((goal * 1000).toLong())
        } else {
            // In what is converted on its way here, there are no other moments to go to.
            start(goal)
        }
    }

    fun playNext() {
        val next = film?.next ?: return
        scope.launch {
            save()
            open(next.id)
        }
    }

    fun retry() {
        val film = film ?: return open(asked)
        isPaused = false
        start(if (time > 0) time else film.start)
    }

    private val names: Map<String, String>
        get() = film?.info?.let(::languagesIn).orEmpty().associateWith { code -> Locale.forLanguageTag(code).displayLanguage.replaceFirstChar(Char::titlecase) }

    val sounds: List<Choice> get() = film?.info?.let { soundChoices(it, names) }.orEmpty()
    val subtitles: List<Choice> get() = film?.let { textChoices(it.files, it.info, names) }.orEmpty()

    fun chooseTrack(id: Long) {
        val info = film?.info ?: return
        if (id == track) return
        track = id
        way = androidWay(info, id.toUInt(), decoders)
        start(time)
    }

    fun chooseText(id: Long) {
        settings.edit { putString("subtitles", if (id == 0L) "off" else "on") }
        show(id)
    }

    private fun show(id: Long) {
        text = id
        isTextMissing = false
        said = emptyList()
        val film = film
        texts = if (id == 0L || film == null) null else Texts(server, film.item.id, id, length).also { it.setShift(shift) }
    }

    fun move(seconds: Double) {
        shift = ((shift + seconds) * 4).roundToInt() / 4.0
        texts?.setShift(shift)
    }

    fun close() {
        player.release()
        // The last moment still has to get there.
        home.scope.launch {
            save()
            home.loadFilms()
        }
        scope.cancel()
    }

    private companion object {
        /** What this device can play by itself. */
        val decoders: List<String> by lazy {
            MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder }.flatMap { it.supportedTypes.toList() }.distinct()
        }
    }
}
