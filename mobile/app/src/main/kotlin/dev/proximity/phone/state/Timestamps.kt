package dev.proximity.phone.state

import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

private val FORMAT = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'").withZone(ZoneOffset.UTC)

fun utcNow(now: Instant = Instant.now()): String = FORMAT.format(now)
