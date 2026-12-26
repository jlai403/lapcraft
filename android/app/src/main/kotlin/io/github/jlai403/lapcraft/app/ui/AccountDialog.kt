package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.publish.PublishRuntime
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.displayMessage
import kotlinx.coroutines.launch

@Composable
internal fun AccountDialog(
    api: CommunityApi,
    tokens: AccountTokenStore,
    email: String,
    signedIn: Boolean,
    tagPrefix: String,
    onDismiss: () -> Unit,
    onSignedIn: (email: String, token: String) -> Unit = { _, _ -> },
    onSignedOut: () -> Unit = {},
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf(email) }
    var code by remember { mutableStateOf("") }
    var sent by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun submit() {
        if (busy) return
        val target = address.trim()
        if (target.isEmpty()) {
            error = "Enter your email."
            return
        }
        busy = true
        error = null
        scope.launch {
            if (!sent) {
                when (val result = api.requestCode(target)) {
                    is CommunityOutcome.Ok -> sent = true
                    is CommunityOutcome.Refused -> error = result.displayMessage
                    is CommunityOutcome.Failed -> error = result.message
                }
            } else {
                when (val result = api.signIn(target, code.trim())) {
                    is CommunityOutcome.Ok -> {
                        tokens.save(result.value)
                        when (val profile = api.me()) {
                            is CommunityOutcome.Ok -> {
                                tokens.saveAccountId(profile.value.id)
                                onSignedIn(target, result.value)
                                onDismiss()
                            }
                            is CommunityOutcome.Refused -> {
                                tokens.clear()
                                error = profile.displayMessage
                            }
                            is CommunityOutcome.Failed -> {
                                tokens.clear()
                                error = profile.message
                            }
                        }
                    }
                    is CommunityOutcome.Refused -> error = result.displayMessage
                    is CommunityOutcome.Failed -> error = result.message
                }
            }
            busy = false
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Account") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (signedIn) {
                    Text(email.ifBlank { "Signed in" }, style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Publishing and fetching use this account.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    OutlinedTextField(
                        value = address,
                        onValueChange = {
                            address = it
                            error = null
                        },
                        label = { Text("Email") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(
                            keyboardType = KeyboardType.Email,
                            imeAction = ImeAction.Next,
                        ),
                        modifier = Modifier.fillMaxWidth().testTag("$tagPrefix-email"),
                    )
                    if (sent) {
                        OutlinedTextField(
                            value = code,
                            onValueChange = {
                                code = it
                                error = null
                            },
                            label = { Text("Sign in code") },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(
                                keyboardType = KeyboardType.Number,
                                imeAction = ImeAction.Done,
                            ),
                            modifier = Modifier.fillMaxWidth().testTag("$tagPrefix-code"),
                        )
                    }
                    error?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                    Text(
                        "We email a six-digit code. No password.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        },
        confirmButton = {
            if (signedIn) {
                TextButton(
                    onClick = {
                        PublishRuntime.cancelAuto(context)
                        tokens.clear()
                        onSignedOut()
                        onDismiss()
                    },
                    modifier = Modifier.testTag("$tagPrefix-signout"),
                ) {
                    Text("Sign out", color = MaterialTheme.colorScheme.error)
                }
            } else {
                TextButton(
                    onClick = { submit() },
                    enabled = !busy && address.isNotBlank() && (!sent || code.length >= 4),
                    modifier = Modifier.testTag("$tagPrefix-primary"),
                ) {
                    Text(if (sent) "Sign in" else "Send code")
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(if (signedIn) "Close" else "Cancel")
            }
        },
    )
}
