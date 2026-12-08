//! Transactional Governor operations on the existing writer.
use super::*;

pub(crate) enum Operation {
    Get(GetGovernorSwitchRequest),
    Set(SetGovernorSwitchRequest),
    Enqueue {
        request: JobRequest,
        owner: repository::OwnerEvidence,
        context: arc_ipc::traffic::LineageContext,
        proof: Option<Box<repository::LineageProof>>,
    },
    Poll {
        request: JobRequest,
        owner: repository::OwnerEvidence,
        context: arc_ipc::traffic::LineageContext,
        proof: Option<Box<repository::LineageProof>>,
    },
    Attach(GovernorJobRequest, repository::ChildEvidence),
    Complete(GovernorJobRequest),
    Launch {
        request: GovernorLaunchRequest,
        owner: repository::OwnerEvidence,
        proof: Option<Box<repository::LineageProof>>,
        release_id: String,
        end: Instant,
    },
    Unspawned {
        id: arc_ipc::jobs::JobId,
        observer: arc_ipc::jobs::ProcessIdentity,
        token: String,
        owner: repository::OwnerEvidence,
    },
}
pub(crate) fn execute(
    connection: &mut Connection,
    operation: Operation,
    reader: Option<&super::super::observation::Observations>,
) -> Result<Value, E> {
    let now = || reader.map_or_else(Instant::now, |r| r.now());
    let provider: &dyn ObservationProvider = reader
        .map(|r| r as &dyn ObservationProvider)
        .unwrap_or(&arc_policy::evaluator::MissingObservation);
    // Phase 4 traffic polish: Lane B's disk I/O level for this writer call,
    // as on the Traffic path (`db_worker::traffic::execute_observed`).
    let _hold = arc_storage::jobs::traffic::hold_scope(super::super::disk_pressure::inputs());
    match operation {
        Operation::Get(query) => {
            let tx = connection.transaction()?;
            let result = state::read_switch(&tx, &query)?;
            tx.commit()?;
            Ok(Value::Get(result))
        }
        Operation::Set(request) => {
            // SAFE-013: no destructive start runs between this commit and the
            // publication of its master switch, and none is still starting.
            // Rejected and conflicting writes publish the unchanged state.
            let starts = crate::sweep::start_guard::exclusive();
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let _control = provider.try_control().ok_or(E::Busy)?;
            // Switch-catalogue contract: a lane's pre-commit effect, then
            // the CAS, then confirm or compensate (`crate::switch_effects`).
            let prepared = match crate::switch_effects::before_commit(&tx, &request)? {
                Ok(prepared) => prepared,
                Err(refused) => return Ok(Value::Set(refused)),
            };
            let undo = |prepared: Option<crate::switch_effects::Prepared>| {
                if let Some(prepared) = prepared {
                    prepared.compensate();
                }
            };
            let committed = state::set_switch(&tx, &request, jobs::now()).and_then(|result| {
                let master = arc_storage::governor::get_switch(&tx)?.enabled;
                Ok((result, master))
            });
            let (result, master) = match committed {
                Ok(value) => value,
                Err(error) => {
                    undo(prepared);
                    return Err(error);
                }
            };
            if let Err(error) = tx.commit() {
                undo(prepared);
                return Err(error.into());
            }
            starts.publish(master);
            drop(starts);
            if let Some(prepared) = prepared {
                prepared.after_commit(connection, &result);
            }
            crate::sweep::refresh_health(connection);
            crate::sweep::telemetry::after_switch_commit(connection);
            Ok(Value::Set(result))
        }
        Operation::Enqueue {
            request,
            owner,
            context,
            proof,
        } => execution::enqueue(
            connection,
            &request,
            &owner,
            traffic::configuration::current().map_err(|_| E::StorageFailure)?,
            &context,
            proof.as_deref(),
            jobs::now(),
            provider,
        )
        .map(Value::Job),
        Operation::Poll {
            request,
            owner,
            context,
            proof,
        } => execution::poll(
            connection,
            &request,
            &owner,
            traffic::configuration::current().map_err(|_| E::StorageFailure)?,
            &context,
            proof.as_deref(),
            jobs::now(),
            provider,
        )
        .map(Value::Job),
        Operation::Attach(
            GovernorJobRequest::Attach {
                job_id,
                observer,
                release_id,
                child,
            },
            evidence,
        ) => execution::attach(
            connection,
            &job_id,
            &observer,
            &release_id,
            &child,
            &evidence,
            jobs::now(),
        )
        .map(Value::Job),
        Operation::Complete(GovernorJobRequest::Complete {
            job_id,
            observer,
            release_id,
            outcome,
        }) => execution::complete(
            connection,
            &job_id,
            &observer,
            &release_id,
            &outcome,
            jobs::now(),
        )
        .map(Value::Job),
        Operation::Unspawned {
            id,
            observer,
            token,
            owner,
        } => {
            execution::unspawned(connection, &id, &observer, &token, &owner, jobs::now())?;
            Ok(Value::Acknowledged)
        }
        Operation::Launch {
            request,
            owner,
            proof,
            release_id,
            end,
        } => {
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let control = reader
                .map(|r| r.control_fence(end))
                .unwrap_or_else(|| Some((end, Box::new(()) as Box<dyn Send>)));
            if now() >= end {
                return Err(E::Busy);
            }
            let Some(job) = arc_storage::jobs::get(&tx, request.job_id())? else {
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::NotFound {},
                    fence: None,
                });
            };
            if job.observer != *request.observer() {
                return Err(E::Conflict);
            }
            let status = repository::status(&tx, request.job_id())?;
            if matches!(
                status,
                arc_ipc::traffic::StatusResult::Cancelled {}
                    | arc_ipc::traffic::StatusResult::Abandoned {}
            ) {
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::Cancelled {},
                    fence: None,
                });
            }
            if job.child.is_some() || job.outcome.is_some() {
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::Unconfirmed {},
                    fence: None,
                });
            }
            let Some(control) = control else {
                // The competing READY owns the lease. This request did not
                // change the job. Check for a prior release before inviting a
                // fresh poll, and let the caller wait outside the writer.
                let recorded = reserved_release_recorded(&tx, request.job_id())?
                    || execution::disposition(&tx, request.job_id())?
                        .is_some_and(|mode| mode.release_id.is_some());
                return Ok(Value::Launch {
                    result: if recorded {
                        GovernorLaunchResult::Unconfirmed {}
                    } else {
                        GovernorLaunchResult::Retry {}
                    },
                    fence: None,
                });
            };
            if execution::prepare(&tx, request.job_id(), jobs::now())? {
                if let GovernorLaunchRequest::Reserved { request: reserved } = &request {
                    if execution::disposition(&tx, request.job_id())?
                        .and_then(|d| d.previous_generation)
                        != Some(reserved.permit_generation)
                    {
                        return Err(E::Conflict);
                    }
                }
                let mut result = execution::claim(
                    &tx,
                    request.job_id(),
                    request.observer(),
                    &owner,
                    &release_id,
                    jobs::now(),
                )?;
                tx.commit()?;
                if let GovernorLaunchResult::Unreserved { valid_for_ms, .. } = &mut result {
                    let remaining = end.saturating_duration_since(now()).as_millis() as u64;
                    // Nothing left this writer on an expired release. Cleanup
                    // uses a new short transaction after dropping both leases.
                    if remaining == 0 {
                        drop(control);
                        execution::unspawned(
                            connection,
                            request.job_id(),
                            request.observer(),
                            &release_id,
                            &owner,
                            jobs::now(),
                        )?;
                        return Err(E::Busy);
                    }
                    *valid_for_ms = remaining.min(MAX_LAUNCH_VALID_FOR_MS);
                }
                let fence =
                    matches!(result, GovernorLaunchResult::Unreserved { .. }).then_some(control);
                return Ok(Value::Launch { result, fence });
            }
            let GovernorLaunchRequest::Reserved { request } = &request else {
                tx.commit()?;
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::Retry {},
                    fence: None,
                });
            };
            if reserved_release_recorded(&tx, &request.job_id)? {
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::Unconfirmed {},
                    fence: None,
                });
            }
            if execution::reservation_invalidated(&tx, request)? {
                tx.commit()?;
                return Ok(Value::Launch {
                    result: GovernorLaunchResult::Retry {},
                    fence: None,
                });
            }
            // Same transaction and common lease as mode selection. Publication
            // lease is acquired afterwards and survives COMMIT through ACK.
            let active = reader.map(|r| r.reader());
            let source = active.as_ref().and_then(|r| r.as_ref());
            let (result, fence) = if let Some(source) = source {
                source.with_launch_deadline(|input, deadline| {
                    let result = (|| {
                        let effective = arc_policy::evaluator::evaluate(input);
                        let result = repository::launch(
                            &tx,
                            request,
                            &owner,
                            proof.as_deref(),
                            &effective,
                            jobs::now(),
                        )?;
                        if matches!(result, arc_ipc::policy::launch::LaunchResult::Ready { .. })
                            && deadline.is_none_or(|d| now() >= d.min(end))
                        {
                            return Err(E::Busy);
                        }
                        tx.commit()?;
                        Ok(result)
                    })();
                    let ready = matches!(
                        result,
                        Ok(arc_ipc::policy::launch::LaunchResult::Ready { .. })
                    );
                    (result, ready)
                })
            } else {
                let fence = reader
                    .map(|r| r.fallback_fence(end))
                    .unwrap_or_else(|| Some((end, Box::new(()) as Box<dyn Send>)));
                let mut result = Err(E::StorageFailure);
                arc_policy::evaluator::MissingObservation.with_observation(&mut |input| {
                    result = repository::launch(
                        &tx,
                        request,
                        &owner,
                        proof.as_deref(),
                        &arc_policy::evaluator::evaluate(input),
                        jobs::now(),
                    );
                });
                let result = result?;
                if matches!(result, arc_ipc::policy::launch::LaunchResult::Ready { .. })
                    && (fence.is_none() || now() >= end)
                {
                    return Err(E::Busy);
                }
                tx.commit()?;
                let ready = matches!(result, arc_ipc::policy::launch::LaunchResult::Ready { .. });
                (Ok(result), if ready { fence } else { None })
            };
            let result = result?;
            let fence =
                fence.map(|(at, fence)| (at.min(end), Box::new((control, fence)) as Box<dyn Send>));
            if matches!(result, arc_ipc::policy::launch::LaunchResult::Ready { .. })
                && fence.as_ref().is_none_or(|(at, _)| now() >= *at)
            {
                drop(fence);
                repository::discard_unreleased_launch(connection, request)?;
                return Err(E::Busy);
            }
            Ok(Value::Launch {
                result: GovernorLaunchResult::Reserved {
                    result: Box::new(result),
                },
                fence,
            })
        }
        _ => Err(E::InvalidRequest),
    }
}

fn reserved_release_recorded(
    connection: &Connection,
    job: &arc_ipc::jobs::JobId,
) -> Result<bool, E> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit_events WHERE id=?1 AND event_type='TRAFFIC_LAUNCH_FENCE')",
        [format!("traffic-launch-{}", job.as_str())],
        |row| row.get(0),
    )?)
}
