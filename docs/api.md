# Edukom student API (ucenik.edukom.org)

Mapped from a HAR of our own logged-in student session (2026-12-10). No values, only shapes.
Base URL: `https://ucenik.edukom.org/api`. All responses are JSON.

## Auth

1. **Microsoft login (MSAL, auth code + PKCE)**
   - tenant `c044e9b9-5738-429d-9aa8-988e602dc6cc`
   - client_id `e2c09592-752d-4cf4-b3da-26bd6d3e2207` (Edukom's SPA app)
   - redirect_uri `https://ucenik.edukom.org/`
   - scope: `Files.Read Files.Read.All openid profile Team.ReadBasic.All TeamSettings.ReadWrite.All User.Read User.Read.All email Team.Create Calendars.Read Calendars.ReadWrite Files.ReadWrite.All offline_access`
   - `POST https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token` (form) → `access_token` (Graph, ~67 min), `refresh_token`, `id_token`.
     SPA redirect ⇒ token request must carry `Origin: https://ucenik.edukom.org`.
2. **`POST /MicrosoftAuthentication/Login`** body `{IdToken, accessToken}` → `{accessToken, refreshToken}`
   - Edukom JWT, **lifetime 900 s**. Claims: nameid, unique_name, selectedRole, role, fullName, selectedRoleId,
     activeSchoolYearId, unlockedSchoolYearIds, availableRoles, selectedSchoolYearId, selectedSchoolId,
     isEdukomLicencedUser, selectedStudentRegisterBookId, personId.
3. **Every API call** sends `Authorization: Bearer <edukom accessToken>` **and** `MicrosoftToken: <graph access_token>`
   (+ `cookiesession1` load-balancer cookie). Whether MicrosoftToken is actually required: TODO test.
4. **Logout:** `POST /Authentication/Revoke` body `{refreshToken, accessToken}`.
5. **Refresh** (captured 2026-12-10, second HAR): on a 401 the site calls
   `POST /Authentication/refreshtoken` with the *expired* Bearer + MicrosoftToken headers and body
   `{refreshToken, accessToken, selectedRole: null, globalFilters: null}` → `{accessToken, refreshToken}`, then retries.
   dnevnikd does the same; fallback: Microsoft `grant_type=refresh_token` (same Origin) + step 2.
6. dnevnikd stores `edukom_access`, `edukom_refresh`, `ms_refresh` in Windows Credential Manager / Android Keystore
   (service `dnevnikd`), never in files.

## Context / IDs

| Endpoint | Gives |
|---|---|
| `GET /User/GetMyAccountDetails` | id, userName, email, firstName, lastName, roleNames, provider |
| `GET /usersetting` | lastSelectedRole, lastSelectedSchoolYearId, lastSelectedSchoolId, lastSelectedStudentRegisterBookId |
| `GET /userSetting/headerItems` | roles → schoolYears[] (id, name, start/endDate, isLocked) → schools[] (id, studentRegisterBookId, name, profession, classLevelTranslateCode) |
| `GET /authorization/roles` | role list |

## Grades

- `GET /StudentCourseGrade/GetAllStudentGrades` → `{grades:[{courseId, courseName, isRequired, grades:[{displayGrade, semesterTypeId}], finalGrades}], canDownloadCertificate, classFinalGrades}`
- `GET /Student/GetStudentCourseGradeDetails?courseId=[&electiveCourseId=]` — courses that have `electiveCourseId` in
  GetAllStudentGrades (foreign languages, vjeronauka) **must** send it, else 500 → `{grades:[{displayGrade, semesterTypeId, date, assessmentType}], finalGrades, literature, teamsLink, studentsInGroup, numberOfClasses, absences}`
- `GET /StudentCourseGrade/GetMyGradesForDasahboard?skip&take` (sic) → `[{course, gradeValueName, assesmentTypeName, createdAt, requestPersonName, gradeDate, gradeApprovalTypeName}]`

## Absences

- `GET /StudentAbsence/GetAllStudentAbsences?studentRegisterBookId=` → `{behaviour, justified, unjustified, nonJustified, workLog*}`
- `POST /StudentAbsence/GetStudentAbsenceForGroupCourse` body `{studentRegisterBookId, schoolYearId, dateFrom, dateTo}` → `[{courseName, teacherName, justificationType(Id), startDate, endDate, startTime, endTime, scheduleClassHour}]`
- `GET /StudentAbsence/GetMyAbsencesForDashboard?skip&take` → `[{course, type, createdAt}]`

## Schedule

- `GET /GroupCourseSchedule/GroupOrTeacherSchedule?startDate&groupId&teacherId` → week grid: `[{orderNumber, classStartTime, classEndTime, classesPerDay:[{dayInWeek, classesInSameTime:[{courseName, teacherFullName, classStatusId, classNote, classTitle, classType, date, isTeacherAbsent, …}]}]}]`
- `GET /GroupCourseSchedule/GetScheduleDependentOnRole?date&groupId` → today: `[{name, orderNumber, startTime, endTime, teacher, classStatusId}]`
- groupId source: TODO (not in headerItems — check JWT/other call)

## Tests, events, announcements, messages

- `GET /CourseAssesmentOnSchedule/GetMyCourseAssesmentOnSchedule?currentDate=` (tests; empty in capture)
- `GET /CourseAssesmentOnSchedule/GetMyAnnoucementsForDashboard?skip&take`
- `POST /Event/GetEventsInRange` body `{startDate, endDate, schoolId, schoolYearId, fromDashboard}`
- `GET /Annoucement/GetAnnoucements?skip&isArchive` → `{data:[{id, titleLatin, contextLatin, createdAt, createdByFullName, category}], moreData}`
- `GET /annoucement/getMyDashboardAnnoucements`, `GET /Annoucement/GetAnnoucementsOfRole?role=`
- `GET /messages/conversations?skip&take`, `GET /messages/unreadMessages` (empty in capture — shape unknown)
- `GET /Notification/GetNumberOfUnseenNotifications` → number
- `GET /notification/notificationsOfType?notificationTypeId&cursor&take`

## Misc

`/Literature/StudentLiterature`, `/GroupCourse/MyExtracurricularActivities`, `/questionAnswer/questions` (FAQ),
`/queryProblem/*`, `/notification/NotificationSettings`, `/SystemVersion/Last`, `/language`.
UI strings: `/assets/i18n/sr-Cyrl-BA.json` (Cyrillic; API also has *Latin fields).
